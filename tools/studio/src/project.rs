use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone)]
pub struct ForbiddenRule {
    pub id: String,
    pub text: String,
}

#[derive(Clone)]
pub struct UnitInfo {
    pub kind: String,
    pub name: String,
    pub rel: String,
    pub role: String,
    pub group: String,
    pub doing: String,
    pub input: String,
    pub output: String,
    pub forbidden: Vec<ForbiddenRule>,
    pub raw_card: String,
}

#[derive(Clone)]
pub struct GateStatus {
    pub icon: String,
    pub name: String,
    pub detail: String,
    pub status: String,
}

#[derive(Clone)]
pub struct CheckResult {
    pub exit_code: i32,
    pub status: String,
    pub summary: String,
    pub gates: Vec<GateStatus>,
    pub unit_issues: BTreeMap<String, Vec<String>>,
    pub failed_rules: BTreeMap<String, Vec<String>>,
    pub raw_output: String,
    pub house_html_exists: bool,
}

pub struct RunResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

pub fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub fn cargo_env_path() -> String {
    let mut parts: Vec<PathBuf> = Vec::new();
    for candidate in ["/opt/homebrew/opt/rustup/bin", "/usr/local/opt/rustup/bin"] {
        if Path::new(candidate).is_dir() {
            parts.push(PathBuf::from(candidate));
        }
    }
    if let Some(home) = home_dir() {
        let cargo_bin = home.join(".cargo").join("bin");
        if cargo_bin.is_dir() {
            parts.push(cargo_bin);
        }
    }
    if let Some(current) = env::var_os("PATH") {
        parts.extend(env::split_paths(&current));
    }
    env::join_paths(parts)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|_| env::var("PATH").unwrap_or_default())
}

pub fn validate_unit_name(name: &str) -> bool {
    !name.is_empty()
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

pub(crate) fn ensure_no_symlink_along(root: &Path, rel: &Path) -> Result<(), String> {
    fn reject_link(path: &Path) -> Result<(), String> {
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                Err("링크 파일이나 링크 폴더는 다룰 수 없습니다.".to_string())
            }
            Ok(_) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("프로젝트 경로 확인 실패: {err}")),
        }
    }
    let mut cur = root.to_path_buf();
    reject_link(&cur)?;
    for component in rel.components() {
        let Component::Normal(name) = component else {
            return Err("잘못된 프로젝트 내부 경로입니다.".to_string());
        };
        cur.push(name);
        reject_link(&cur)?;
    }
    Ok(())
}

fn clean_rel_parts(rel_path: &str) -> Result<Vec<&str>, String> {
    if rel_path.is_empty() || rel_path.contains('\\') || rel_path.starts_with('/') {
        return Err("허용되지 않는 파일 경로입니다.".to_string());
    }
    let path = Path::new(rel_path);
    let mut parts = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg
                    .to_str()
                    .ok_or_else(|| "잘못된 파일 이름입니다.".to_string())?;
                if s.is_empty() || s.starts_with('.') {
                    return Err("숨김 파일이나 빈 이름은 다룰 수 없습니다.".to_string());
                }
                parts.push(s);
            }
            _ => return Err("상위 폴더로 나가는 경로는 허용되지 않습니다.".to_string()),
        }
    }
    if parts.is_empty() {
        return Err("비어 있는 경로입니다.".to_string());
    }
    Ok(parts)
}

fn is_allowed_code_file(parts: &[&str]) -> bool {
    match parts {
        ["blocks" | "doors", name, "Cargo.toml"] => validate_unit_name(name),
        ["blocks" | "doors", name, "src" | "tests", rest @ ..] => {
            validate_unit_name(name) && rest.last().is_some_and(|f| f.ends_with(".rs"))
        }
        ["app", "Cargo.toml"] | ["app", "src", "main.rs"] => true,
        ["app", "tests", rest @ ..] | ["app", "src", "flows", rest @ ..] => {
            rest.last().is_some_and(|f| f.ends_with(".rs"))
        }
        _ => false,
    }
}

pub fn atomic_write(path: &Path, content: &str) -> Result<(), String> {
    let name = path.file_name().ok_or("저장할 파일 이름이 없습니다.")?;
    let permissions = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !meta.permissions().readonly() => Some(meta.permissions()),
        Ok(_) => return Err(format!("쓸 수 있는 일반 파일이 아닙니다: {}", path.display())),
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err.to_string()),
    };
    let (temp_path, mut file) = loop {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|err| err.to_string())?
            .as_nanos();
        let mut temp_name = name.to_owned();
        temp_name.push(format!(".tmp.{}.{nanos}", std::process::id()));
        let temp_path = path.with_file_name(temp_name);
        match fs::File::create_new(&temp_path) {
            Ok(file) => break (temp_path, file),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err.to_string()),
        }
    };
    let result = (|| {
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp_path, path)
    })();
    result.map_err(|err| match fs::remove_file(&temp_path) {
        Ok(()) => err.to_string(),
        Err(cleanup) => format!("{err}. 임시 파일 정리 실패 ({}): {cleanup}", temp_path.display()),
    })
}

pub fn write_project_file(root: &Path, rel_path: &str, content: &str) -> Result<(), String> {
    let parts = clean_rel_parts(rel_path)?;
    if !is_allowed_code_file(&parts) {
        return Err(format!(
            "틀 규칙상 '{rel_path}' 위치에는 쓸 수 없습니다. 블록·통로 코드와 조립 파일만 수정할 수 있습니다."
        ));
    }
    let rel = PathBuf::from(rel_path);
    ensure_no_symlink_along(root, &rel)?;
    let full = root.join(&rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("폴더 만들기 실패: {e}"))?;
    }
    atomic_write(&full, content).map_err(|e| format!("파일 쓰기 실패: {e}"))
}

pub fn write_card_file(root: &Path, unit_rel: &str, content: &str) -> Result<(), String> {
    let parts = clean_rel_parts(unit_rel)?;
    match parts.as_slice() {
        ["blocks" | "doors", name] if validate_unit_name(name) => {}
        _ => return Err("올바른 블록 또는 통로 이름이 아닙니다.".to_string()),
    }
    let card_rel = PathBuf::from(unit_rel).join("CARD.md");
    ensure_no_symlink_along(root, &card_rel)?;
    if !root.join(unit_rel).is_dir() {
        return Err("저장할 블록 또는 통로 폴더를 찾을 수 없습니다.".to_string());
    }
    atomic_write(&root.join(card_rel), content).map_err(|e| format!("카드 저장 실패: {e}"))
}

const RUST_RAW_KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "else", "enum", "extern", "false", "fn", "for", "if",
    "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "static",
    "struct", "trait", "true", "type", "unsafe", "use", "where", "while", "async", "await", "dyn",
    "abstract", "become", "box", "do", "final", "gen", "macro", "override", "priv", "try",
    "typeof", "unsized", "virtual", "yield",
];

fn is_rust_raw_keyword(name: &str) -> bool {
    RUST_RAW_KEYWORDS.contains(&name)
}

fn is_rust_keyword(name: &str) -> bool {
    is_rust_raw_keyword(name)
        || matches!(name, "crate" | "self" | "Self" | "super" | "std" | "core" | "alloc")
}

pub fn validate_frame_rel(rel: &str) -> Result<PathBuf, String> {
    let parts = clean_rel_parts(rel)?;
    match parts.as_slice() {
        ["app", "src", "main.rs"] => Ok(PathBuf::from("app/src/main.rs")),
        ["app", "src", "flows", file] => {
            if let Some(name) = file.strip_suffix(".rs")
                && validate_unit_name(name)
                && !is_rust_keyword(name)
            {
                return Ok(PathBuf::from(format!("app/src/flows/{file}")));
            }
            Err("수정할 수 없는 앱 프레임 경로입니다. (app/src/main.rs 또는 app/src/flows/<이름>.rs만 허용)".into())
        }
        _ => Err("수정할 수 없는 앱 프레임 경로입니다. (app/src/main.rs 또는 app/src/flows/<이름>.rs만 허용)".into()),
    }
}

pub fn read_frame_file(root: &Path, rel: &str) -> Result<String, String> {
    let path = validate_frame_rel(rel)?;
    ensure_no_symlink_along(root, &path)?;
    let full = root.join(&path);
    if !full.is_file() {
        return Err(format!("프레임 파일을 찾을 수 없습니다: {rel}"));
    }
    fs::read_to_string(&full).map_err(|e| format!("프레임 읽기 실패: {e}"))
}

pub fn write_frame_file(root: &Path, rel: &str, content: &str, create_only: bool) -> Result<(), String> {
    let path = validate_frame_rel(rel)?;
    ensure_no_symlink_along(root, &path)?;
    let full = root.join(&path);
    if create_only && full.exists() {
        return Err(format!("이미 있는 조립 흐름입니다: {rel}"));
    }
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("프레임 폴더 생성 실패: {e}"))?;
    }
    atomic_write(&full, content).map_err(|e| format!("프레임 저장 실패: {e}"))
}

fn default_role(kind: &str) -> &'static str {
    if kind == "doors" { "외부 연결" } else { "핵심 규칙" }
}

fn trimmed_or<'a>(text: &'a str, fallback: &'a str) -> &'a str {
    match text.trim() {
        "" => fallback,
        value => value,
    }
}

pub fn parse_card(kind: &str, name: &str, raw_card: String) -> UnitInfo {
    let mut sections: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in raw_card.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            let key = heading.trim().to_string();
            sections.entry(key.clone()).or_default();
            current = Some(key);
        } else if let Some(ref key) = current
            && !trimmed.is_empty()
        {
            sections.entry(key.clone()).or_default().push(trimmed.to_string());
        }
    }

    let join_section = |name: &str| -> String {
        sections
            .get(name)
            .map(|lines| lines.join("\n"))
            .unwrap_or_default()
    };

    let mut forbidden = Vec::new();
    if let Some(lines) = sections.get("금지 사항") {
        for line in lines {
            if let Some(rest) = line.strip_prefix("- [")
                && let Some((id, text)) = rest.split_once(']')
            {
                let id = id.trim().to_string();
                let text = text.trim().to_string();
                if !id.is_empty() {
                    forbidden.push(ForbiddenRule { id, text });
                }
            }
        }
    }

    UnitInfo {
        kind: kind.to_string(),
        name: name.to_string(),
        rel: format!("{kind}/{name}"),
        role: trimmed_or(&join_section("역할"), default_role(kind)).to_string(),
        group: trimmed_or(&join_section("그룹"), "공통").to_string(),
        doing: join_section("하는 일"),
        input: join_section("입력"),
        output: join_section("출력"),
        forbidden,
        raw_card,
    }
}

pub fn format_card(
    role: &str, group: &str, doing: &str, input: &str, output: &str, forbidden: &[ForbiddenRule],
) -> String {
    let doing = trimmed_or(doing, "설명이 아직 없습니다.");
    let input = trimmed_or(input, "없음");
    let output = trimmed_or(output, "없음");
    let mut out = format!("## 하는 일\n\n{doing}\n\n## 입력\n\n{input}\n\n## 출력\n\n{output}\n\n## 금지 사항\n\n");
    if forbidden.is_empty() {
        out.push_str("- [N1] 잘못된 입력은 거부한다\n");
    } else {
        for rule in forbidden {
            let id = rule.id.trim();
            let text = rule.text.trim();
            if !id.is_empty() && !text.is_empty() {
                out.push_str(&format!("- [{id}] {text}\n"));
            }
        }
    }
    for (title, text) in [("역할", role.trim()), ("그룹", group.trim())] {
        if !text.is_empty() {
            out.push_str(&format!("\n## {title}\n\n{text}\n"));
        }
    }
    out
}

pub fn scan_units(root: &Path) -> Vec<UnitInfo> {
    let mut units = Vec::new();
    for kind in ["blocks", "doors"] {
        if ensure_no_symlink_along(root, Path::new(kind)).is_err() {
            continue;
        }
        let dir = root.join(kind);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| !n.starts_with('.'))
            .collect();
        names.sort();
        for name in names {
            let card = Path::new(kind).join(&name).join("CARD.md");
            if ensure_no_symlink_along(root, &card).is_err() {
                continue;
            }
            let card = root.join(card);
            let raw_card = if card.is_file() {
                fs::read_to_string(card).unwrap_or_default()
            } else {
                String::new()
            };
            units.push(parse_card(kind, &name, raw_card));
        }
    }
    units
}

fn flow_tokens(mut src: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || loop {
        src = src.trim_start();
        let first = src.chars().next()?;
        if src.starts_with("//") {
            src = src.split_once('\n').map_or("", |(_, tail)| tail);
            continue;
        }
        if let Some(mut rest) = src.strip_prefix("/*") {
            let mut depth = 1;
            while depth > 0 {
                let at = rest.find(['/', '*'])?;
                rest = &rest[at..];
                if let Some(tail) = rest.strip_prefix("*/") {
                    depth -= 1;
                    rest = tail;
                } else if let Some(tail) = rest.strip_prefix("/*") {
                    depth += 1;
                    rest = tail;
                } else {
                    rest = &rest[1..];
                }
            }
            src = rest;
            continue;
        }
        if let Some(raw) = ["br", "cr", "r"].iter().find_map(|prefix| src.strip_prefix(prefix)) {
            let hashes = raw.len() - raw.trim_start_matches('#').len();
            if let Some(body) = raw[hashes..].strip_prefix('"') {
                let end = format!("\"{}", &raw[..hashes]);
                src = body.split_once(&end).map_or("", |(_, tail)| tail);
                return Some("");
            }
        }
        let body = &src[first.len_utf8()..];
        if first == '"' || (first == '\'' && (body.starts_with('\\') || body.chars().nth(1) == Some('\''))) {
            let mut chars = body.chars();
            while let Some(ch) = chars.next() {
                if ch == first { break; }
                if ch == '\\' { chars.next(); }
            }
            src = chars.as_str();
            return Some("");
        }
        if let Some(tail) = src.strip_prefix("::") {
            src = tail;
            return Some("::");
        }
        let ident = src.strip_prefix("r#").unwrap_or(src);
        let end = ident.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(ident.len());
        if end > 0 {
            src = &ident[end..];
            return Some(&ident[..end]);
        }
        let token = &src[..first.len_utf8()];
        src = body;
        return Some(token);
    })
}

fn flow_references(source: &str) -> BTreeSet<&str> {
    let mut previous = "";
    let mut references = BTreeSet::new();
    for token in flow_tokens(source) {
        if token == "::" {
            references.insert(previous);
        } else if previous == "use" {
            references.insert(token);
        }
        previous = token;
    }
    references
}

fn is_module_name(token: &str) -> bool {
    token.starts_with(|c: char| c.is_alphabetic() || c == '_')
}

fn module_declarations(source: &str) -> (bool, Vec<PathBuf>) {
    let mut tokens = flow_tokens(source).peekable();
    let mut scope = PathBuf::new();
    let mut files = Vec::new();
    let mut flows_declared = false;
    let mut body_depth = 0usize;
    while let Some(token) = tokens.next() {
        match token {
            "{" => body_depth += 1,
            "}" if body_depth != 0 => body_depth -= 1,
            "}" => { scope.pop(); }
            "mod" if body_depth == 0 => {
                let Some(name) = tokens.next_if(|t| is_module_name(t)) else { continue };
                let Some(end) = tokens.next_if(|t| matches!(*t, ";" | "{")) else { continue };
                flows_declared |= scope.as_os_str().is_empty() && name == "flows";
                if end == "{" {
                    scope.push(name);
                } else {
                    files.push(scope.join(name));
                }
            }
            _ => {}
        }
    }
    (flows_declared, files)
}

fn flow_module(file: &Path) -> PathBuf {
    let module = file.strip_prefix("app/src").expect("조립 소스 경로");
    if module.ends_with("mod.rs") {
        module.parent().unwrap_or(Path::new("")).to_owned()
    } else {
        module.with_extension("")
    }
}

fn linked_flow_modules(sources: &[(PathBuf, String)]) -> BTreeSet<PathBuf> {
    let Some((_, main)) = sources.iter().find(|(path, _)| path == Path::new("app/src/main.rs")) else {
        return BTreeSet::new();
    };
    let (declared, mut pending) = module_declarations(main);
    if !declared {
        return BTreeSet::new();
    }
    pending.retain(|path| path.starts_with("flows"));
    let mut tokens = flow_tokens(main).peekable();
    while let Some(token) = tokens.next() {
        if token == "flows" {
            let mut path = PathBuf::from("flows");
            while tokens.next_if_eq(&"::").is_some() {
                let Some(name) = tokens.next_if(|t| is_module_name(t)) else { break };
                path.push(name);
                pending.push(path.clone());
            }
        }
    }
    let modules: BTreeMap<_, _> = sources.iter().map(|(file, code)| (flow_module(file), code)).collect();
    let mut linked = BTreeSet::new();
    while let Some(path) = pending.pop() {
        if linked.insert(path.clone()) && let Some(code) = modules.get(&path) {
            let (_, children) = module_declarations(code);
            pending.extend(children.iter().map(|child| path.join(child)));
        }
    }
    linked
}

pub fn scan_architecture(root: &Path, units: &[UnitInfo]) -> Value {
    let mut files = Vec::new();
    for (rel, recursive) in [("app/src/main.rs", false), ("app/src/flows", true)] {
        let rel = Path::new(rel);
        if ensure_no_symlink_along(root, rel).is_ok() {
            visit_files(root, rel, recursive, &mut |file, meta| {
                if meta.is_file() && file.extension().is_some_and(|ext| ext == "rs") {
                    files.push(file.to_owned());
                }
            });
        }
    }
    files.sort_by(|a, b| {
        let main = Path::new("app/src/main.rs");
        (a != main, a).cmp(&(b != main, b))
    });

    let mut flows = Vec::new();
    let mut edges = Vec::new();
    let sources: Vec<_> = files.into_iter().filter_map(|file| {
        fs::read_to_string(root.join(&file)).ok().map(|code| (file, code))
    }).collect();
    let linked = linked_flow_modules(&sources);
    for (file, source) in sources {
        let id = file.to_string_lossy().replace('\\', "/");
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        let is_main = file == Path::new("app/src/main.rs");
        let unlinked = !is_main && !linked.contains(&flow_module(&file));
        let references = flow_references(&source);
        let uses: Vec<_> = units.iter()
            .filter(|unit| references.contains(unit.name.as_str()))
            .map(|unit| unit.rel.as_str())
            .collect();
        edges.extend(uses.iter().map(|unit| json!({ "from": id, "to": unit })));
        flows.push(json!({ "id": id, "name": name, "uses": uses, "unlinked": unlinked }));
    }
    json!({ "flows": flows, "edges": edges })
}

pub fn watch_fingerprint(root: &Path) -> String {
    watch_fingerprints(root).0
}

pub(crate) fn watch_fingerprints(root: &Path) -> (String, String) {
    let mut files = Vec::new();
    let mut collect = |rel: &Path, meta: &fs::Metadata| {
        let attributes = (!meta.is_dir()).then(|| (meta.len(), meta.modified().ok()));
        files.push((rel.to_owned(), meta.is_symlink(), attributes));
    };
    for dir in ["blocks", "doors", "app", "tools/check/src"] {
        let rel = Path::new(dir);
        if ensure_no_symlink_along(root, rel.parent().unwrap_or(Path::new(""))).is_ok() {
            visit_files(root, rel, true, &mut collect);
        }
    }
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "check",
        "rust-toolchain",
        "rust-toolchain.toml",
        "tools/check/Cargo.toml",
        "tools/check/Cargo.lock",
        ".agents/hooks.json",
        ".claude/settings.json",
        ".claude/settings.local.json",
        ".codex/config.toml",
        ".codex/hooks.json",
        ".cargo/config",
        ".cargo/config.toml",
    ] {
        let rel = Path::new(file);
        if ensure_no_symlink_along(root, rel.parent().unwrap_or(Path::new(""))).is_ok() {
            visit_files(root, rel, false, &mut collect);
        }
    }
    files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut hasher = DefaultHasher::new();
    files.hash(&mut hasher);
    let inputs = format!("{:016x}", hasher.finish());
    let report = Path::new("target/check.html");
    if ensure_no_symlink_along(root, report).is_ok() {
        visit_files(root, report, false, &mut |_, meta| {
            (report, meta.len(), meta.modified().ok()).hash(&mut hasher);
        });
    }
    (format!("{:016x}", hasher.finish()), inputs)
}

fn visit_files(root: &Path, rel: &Path, recursive: bool, visit: &mut impl FnMut(&Path, &fs::Metadata)) {
    let path = root.join(rel);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return;
    };
    if recursive && meta.is_dir() && rel.ends_with("target") && !rel.starts_with("app/src/flows") {
        return;
    }
    visit(rel, &meta);
    if recursive && meta.is_dir() && let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            visit_files(root, &rel.join(entry.file_name()), true, visit);
        }
    }
}

fn clean_command(program: &str, root: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(root).env_clear();
    #[cfg(windows)]
    let keys: &[&str] = &[
        "USERPROFILE", "HOME", "HOMEDRIVE", "HOMEPATH", "SYSTEMROOT", "SYSTEMDRIVE",
        "TEMP", "TMP", "APPDATA", "LOCALAPPDATA", "COMSPEC", "PATHEXT", "WINDIR", "LANG",
        "CARGO_HOME", "RUSTUP_HOME",
    ];
    #[cfg(not(windows))]
    let keys: &[&str] = &["HOME", "TMPDIR", "LANG", "CARGO_HOME", "RUSTUP_HOME"];
    for key in keys {
        if let Some(val) = env::var_os(key) {
            cmd.env(key, val);
        }
    }
    cmd.env("PATH", cargo_env_path());
    cmd
}

pub fn run_check(root: &Path, offline: bool) -> CheckResult {
    #[cfg(windows)]
    let mut cmd = if root.join("check.cmd").is_file() {
        let mut c = clean_command("cmd", root);
        c.args(["/C", "check.cmd"]);
        c
    } else {
        let mut c = clean_command("sh", root);
        c.arg("check");
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = clean_command("sh", root);
        c.arg("check");
        c
    };
    if offline {
        cmd.arg("--offline");
    }

    match cmd.output() {
        Ok(out) => {
            let exit_code = out.status.code().unwrap_or(1);
            let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            let raw_output = if stderr.trim().is_empty() {
                stdout.clone()
            } else {
                format!("{stdout}\n{stderr}")
            };
            parse_check_output(root, exit_code, &raw_output)
        }
        Err(err) => CheckResult {
            exit_code: 1,
            status: "fail".to_string(),
            summary: format!("점검을 실행하지 못했습니다: {err}"),
            gates: Vec::new(),
            unit_issues: BTreeMap::new(),
            failed_rules: BTreeMap::new(),
            raw_output: err.to_string(),
            house_html_exists: false,
        },
    }
}

fn issue_location<'a>(root: &Path, detail: &'a str) -> Option<(&'a str, &'a str)> {
    let detail = ["실패: ", "건너뜀: ", "돌지 않음: "].iter()
        .find_map(|prefix| detail.strip_prefix(prefix)).unwrap_or(detail);
    let detail = root.to_str().and_then(|root| detail.strip_prefix(root))
        .and_then(|rest| rest.strip_prefix('/').or_else(|| rest.strip_prefix('\\'))).unwrap_or(detail);
    if let Some(message) = detail.strip_prefix("조립(app):") {
        return Some(("app", message));
    }
    let path_end = detail.find(|c: char| c == ':' || c.is_whitespace()).unwrap_or(detail.len());
    let path = &detail[..path_end];
    let mut parts = path.split(['/', '\\']);
    let kind = parts.next()?;
    let owner = match kind {
        "app" => "app",
        "blocks" | "doors" => {
            let name = parts.next().filter(|name| !name.is_empty())?;
            &path[..kind.len() + 1 + name.len()]
        }
        _ => return None,
    };
    Some((owner, &detail[path_end..]))
}

fn issue_rule_ids(message: &str) -> BTreeSet<String> {
    let message = message.split_once("형태로 적습니다:").map_or(message, |(_, example)| example);
    let bracketed = message.match_indices("[N").filter_map(|(at, _)| {
        message[at + 2..].split_once(']').map(|(digits, _)| digits)
    });
    let test_names = message.split(|c: char| !c.is_alphanumeric() && c != '_').filter_map(|word| {
        word.strip_prefix('n')?.split_once('_').map(|(digits, _)| digits)
    });
    bracketed.chain(test_names)
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .map(|s| format!("N{s}"))
        .collect()
}

fn parse_check_output(root: &Path, exit_code: i32, raw: &str) -> CheckResult {
    let mut gates = Vec::new();
    let mut summary = String::new();
    let mut unit_issues = BTreeMap::<String, Vec<String>>::new();
    let mut failed_rules = BTreeMap::<String, BTreeSet<String>>::new();
    let mut last_owner = None;
    for line in raw.lines() {
        let trimmed = line.trim();
        let (icon, st) = if line.starts_with("✅ ") {
            ("✅", "ok")
        } else if line.starts_with("⚠️ ") {
            ("⚠️", "skip")
        } else if line.starts_with("❌ ") {
            ("❌", "fail")
        } else {
            ("", "")
        };
        if let Some(after) = line.strip_prefix("결과:") {
            summary = after.trim().to_string();
            last_owner = None;
            continue;
        }
        let detail = if !icon.is_empty() {
            let rest = trimmed.trim_start_matches(icon).trim();
            let (name, detail) = rest.split_once(':').unwrap_or((rest, ""));
            gates.push(GateStatus {
                icon: icon.to_string(),
                name: name.trim().to_string(),
                detail: detail.trim().to_string(),
                status: st.to_string(),
            });
            last_owner = None;
            detail.trim()
        } else if let Some(detail) = line.strip_prefix("     ") {
            detail
        } else {
            continue;
        };
        if gates.last().is_none_or(|gate| gate.status != "fail") {
            continue;
        }
        let location = if detail.starts_with(char::is_whitespace) {
            last_owner.map(|owner| (owner, detail))
        } else {
            issue_location(root, detail)
        };
        last_owner = location.map(|(owner, _)| owner);
        if let Some((owner, message)) = location {
            unit_issues.entry(owner.to_string()).or_default().push(detail.trim().to_string());
            if owner != "app" {
                let ids = issue_rule_ids(message);
                if !ids.is_empty() {
                    failed_rules.entry(owner.to_string()).or_default().extend(ids);
                }
            }
        }
    }

    let status = match exit_code {
        0 => "pass",
        2 => "skip",
        _ => "fail",
    }
    .to_string();

    if summary.is_empty() {
        summary = match exit_code {
            0 => "모든 약속과 점검을 통과했습니다.".to_string(),
            2 => "실패는 없지만 확인하지 못한 항목이 있습니다.".to_string(),
            _ => "점검에서 고쳐야 할 부분이 나왔습니다.".to_string(),
        };
    }

    let house_html_exists = root.join("target/check.html").is_file();

    CheckResult {
        exit_code,
        status,
        summary,
        gates,
        unit_issues,
        failed_rules: failed_rules.into_iter().map(|(owner, ids)| (owner, ids.into_iter().collect())).collect(),
        raw_output: raw.to_string(),
        house_html_exists,
    }
}

pub fn run_cargo_update_workspace(root: &Path) -> Result<(), String> {
    let out = clean_command("cargo", root)
        .args(["update", "--workspace"])
        .output()
        .map_err(|e| format!("cargo update 실행 실패: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("부품 연결(cargo update) 실패: {err}"))
    }
}

fn read_app_manifest(root: &Path) -> Result<String, String> {
    ensure_no_symlink_along(root, Path::new("app/Cargo.toml"))?;
    fs::read_to_string(root.join("app/Cargo.toml"))
        .map_err(|e| format!("app/Cargo.toml 읽기 실패: {e}"))
}

fn manifest_section(lines: &[&str], header: &str) -> Option<std::ops::Range<usize>> {
    fn heading(line: &str) -> &str {
        line.split('#').next().unwrap_or("").trim()
    }
    let start = lines
        .iter()
        .position(|line| heading(line) == header)? + 1;
    let count = lines[start..]
        .iter()
        .take_while(|line| !heading(line).starts_with('['))
        .count();
    Some(start..start + count)
}

fn dependency_key(line: &str) -> Option<&str> {
    line.split_once('=').map(|(key, _)| key.trim())
}

fn has_dependency(lines: &[&str], header: &str, name: &str) -> bool {
    manifest_section(lines, header).is_some_and(|section| {
        lines[section].iter().any(|line| dependency_key(line) == Some(name))
    })
}

pub fn append_app_dependency(root: &Path, kind: &str, name: &str) -> Result<(), String> {
    let content = read_app_manifest(root)?;
    let mut lines: Vec<&str> = content.lines().collect();
    let dep_line = format!("{name} = {{ path = \"../{kind}/{name}\" }}");
    if let Some(section) = manifest_section(&lines, "[dependencies]") {
        if lines[section.clone()]
            .iter()
            .any(|line| dependency_key(line) == Some(name))
        {
            return Ok(());
        }
        lines.insert(section.start, &dep_line);
    } else {
        lines.extend(["[dependencies]", &dep_line]);
    }
    let updated = format!("{}\n", lines.join("\n"));
    atomic_write(&root.join("app/Cargo.toml"), &updated)
        .map_err(|e| format!("app/Cargo.toml 쓰기 실패: {e}"))
}

pub fn remove_app_dependency(root: &Path, name: &str) -> Result<(), String> {
    let content = read_app_manifest(root)?;
    let mut lines: Vec<&str> = content.split_inclusive('\n').collect();
    for header in ["[dependencies]", "[dev-dependencies]"] {
        if let Some(section) = manifest_section(&lines, header) {
            for line in &mut lines[section] {
                if dependency_key(line) == Some(name) {
                    *line = "";
                }
            }
        }
    }
    atomic_write(&root.join("app/Cargo.toml"), &lines.concat())
        .map_err(|e| format!("app/Cargo.toml 쓰기 실패: {e}"))
}

pub(crate) struct UnitManifestBackup {
    app: String,
    lock: Option<String>,
}

fn unit_change_manifest(root: &Path) -> Result<UnitManifestBackup, String> {
    for path in ["Cargo.toml", "Cargo.lock"] {
        ensure_no_symlink_along(root, Path::new(path))?;
    }
    let lock = match fs::read_to_string(root.join("Cargo.lock")) {
        Ok(contents) => Some(contents),
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(format!("Cargo.lock 읽기 실패: {err}")),
    };
    Ok(UnitManifestBackup { app: read_app_manifest(root)?, lock })
}

pub(crate) fn prepare_new_unit(root: &Path, rel: &Path, name: &str) -> Result<UnitManifestBackup, String> {
    ensure_no_symlink_along(root, rel)?;
    let manifest = unit_change_manifest(root)?;
    let lines: Vec<_> = manifest.app.lines().collect();
    if has_dependency(&lines, "[dependencies]", name)
        || ["blocks", "doors"]
            .iter()
            .any(|kind| root.join(kind).join(name).exists())
    {
        return Err(format!("'{name}' 이름은 이미 프로젝트에서 사용 중입니다."));
    }
    let dir = root.join(rel);
    let parent = dir.parent().ok_or("올바른 부품 경로가 아닙니다.")?;
    fs::create_dir_all(parent).map_err(|e| format!("폴더 생성 실패: {e}"))?;
    fs::create_dir(dir).map_err(|e| format!("부품 폴더 생성 실패: {e}"))?;
    Ok(manifest)
}

fn restore_unit_manifests(root: &Path, original: &UnitManifestBackup) -> Result<(), String> {
    let mut errors = Vec::new();
    for (name, contents) in [("app/Cargo.toml", Some(original.app.as_str())), ("Cargo.lock", original.lock.as_deref())] {
        let path = root.join(name);
        let restore = || {
            ensure_no_symlink_along(root, Path::new(name))?;
            if let Some(text) = contents {
                if !fs::read(&path).is_ok_and(|bytes| bytes == text.as_bytes()) {
                    atomic_write(&path, text)?;
                }
            } else {
                match fs::remove_file(&path) {
                    Ok(()) => (),
                    Err(err) if err.kind() == io::ErrorKind::NotFound => (),
                    Err(err) => return Err(err.to_string()),
                }
            }
            Ok(())
        };
        if let Err(err) = restore() {
            errors.push(format!("{name} 복구 실패: {err}"));
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join(". ")) }
}

pub(crate) fn update_unit_dependency(
    root: &Path,
    original: &UnitManifestBackup,
    edit: Result<(), String>,
) -> Result<(), String> {
    if let Err(err) = edit.and_then(|()| run_cargo_update_workspace(root)) {
        restore_unit_manifests(root, original).map_err(|e| format!("{err}. {e}"))?;
        return Err(err);
    }
    Ok(())
}

const CUSTOM_UNIT_LIB: &str = r#"pub fn run(input: &str) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("입력이 비어 있습니다.".to_string());
    }
    Ok(input.to_string())
}
"#;

const CUSTOM_BLOCK_TEST: &str = r#"
#[cfg(test)]
mod tests {
    use super::run;

    #[test]
    fn n1_빈_입력은_받지_않는다() {
        assert!(run("   ").is_err());
    }
}
"#;

fn door_test_crate_name(name: &str) -> String {
    if is_rust_raw_keyword(name) {
        format!("r#{name}")
    } else {
        name.to_owned()
    }
}

pub fn create_custom_unit(
    root: &Path, kind: &str, name: &str, doing: &str, role: &str, group: &str,
) -> Result<(), String> {
    if !matches!(kind, "blocks" | "doors") || !validate_unit_name(name) {
        return Err("올바른 블록 또는 통로 이름이 아닙니다.".to_string());
    }
    if matches!(name, "std" | "test")
        || (kind == "doors" && matches!(name, "crate" | "self" | "super"))
    {
        return Err(format!(
            "'{name}' 이름으로는 부품 시험을 컴파일할 수 없습니다. 다른 이름을 입력해 주세요."
        ));
    }
    let rel = format!("{kind}/{name}");
    let manifest = prepare_new_unit(root, Path::new(&rel), name)?;
    let create = || {
        let card = format_card(
            trimmed_or(role, default_role(kind)),
            trimmed_or(group, "공통"),
            trimmed_or(doing, "새 부품 설명"),
            "글자 입력",
            "처리 결과",
            &[ForbiddenRule {
                id: "N1".to_string(),
                text: "빈 입력은 받지 않는다".to_string(),
            }],
        );
        write_card_file(root, &rel, &card)?;
        let package = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n"
        );
        write_project_file(root, &format!("{rel}/Cargo.toml"), &package)?;
        let mut lib = CUSTOM_UNIT_LIB.to_string();
        if kind == "blocks" {
            lib.push_str(CUSTOM_BLOCK_TEST);
        } else {
            let crate_name = door_test_crate_name(name);
            let test = format!(
                r#"#[test]
fn n1_빈_입력은_받지_않는다() {{
    assert!({crate_name}::run("   ").is_err());
}}
"#
            );
            write_project_file(root, &format!("{rel}/tests/basic.rs"), &test)?;
        }
        write_project_file(root, &format!("{rel}/src/lib.rs"), &lib)?;
        update_unit_dependency(root, &manifest, append_app_dependency(root, kind, name))
    };
    if let Err(err) = create() {
        fs::remove_dir_all(root.join(&rel)).map_err(|e| format!("{err}. 새 부품 폴더 정리 실패: {e}"))?;
        return Err(err);
    }
    Ok(())
}

pub fn remove_unit(root: &Path, unit_rel: &str) -> Result<(), String> {
    let parts = clean_rel_parts(unit_rel)?;
    let &[kind, name] = parts.as_slice() else {
        return Err("올바른 부품 경로가 아닙니다.".to_string());
    };
    if !matches!(kind, "blocks" | "doors")
        || !validate_unit_name(name)
        || unit_rel != format!("{kind}/{name}")
    {
        return Err("올바른 부품 경로가 아닙니다.".to_string());
    }
    ensure_no_symlink_along(root, Path::new(unit_rel))?;
    let unit_dir = root.join(unit_rel);
    if !unit_dir.is_dir() {
        return Err("제거할 부품 폴더를 찾을 수 없습니다.".to_string());
    }
    let manifest = unit_change_manifest(root)?;
    let staging = root.join(kind).join(format!(".remove-{name}"));
    let done = Path::new(kind).join(format!(".remove-done-{name}"));
    ensure_no_symlink_along(root, &done)?;
    let done = root.join(done);
    if done.try_exists().map_err(|e| e.to_string())? {
        return Err("이전 부품 제거 기록이 남아 있습니다.".into());
    }
    fs::create_dir(&staging).map_err(|e| format!("부품 임시 보관 폴더 생성 실패: {e}"))?;
    let saved = staging.join(name);
    let journal = json!([manifest.app, manifest.lock]).to_string();
    let prepare = || -> io::Result<()> {
        let mut file = fs::File::create_new(staging.join(REMOVE_MANIFESTS))?;
        file.write_all(journal.as_bytes())?;
        file.sync_all()?;
        fs::rename(&unit_dir, &saved)
    };
    if let Err(err) = prepare() {
        fs::remove_dir_all(&staging).map_err(|e| format!("{err}. 임시 폴더 정리 실패: {e}"))?;
        return Err(format!("부품 폴더 이동 실패: {err}"));
    }
    let remove = remove_app_dependency(root, name)
        .and_then(|()| run_cargo_update_workspace(root))
        .and_then(|()| fs::rename(&staging, &done).map_err(|e| format!("제거 완료 기록 실패: {e}")));
    if let Err(err) = remove {
        restore_unit_manifests(root, &manifest).map_err(|e| format!("{err}. {e}"))?;
        fs::rename(saved, unit_dir).map_err(|e| format!("{err}. 부품 복구 실패: {e}"))?;
        fs::remove_dir_all(staging).map_err(|e| format!("{err}. 임시 폴더 정리 실패: {e}"))?;
        return Err(err);
    }
    fs::remove_dir_all(&done).map_err(|e| {
        format!("제거한 부품의 임시 폴더 정리 실패 ({}): {e}", done.display())
    })
}

const REMOVE_MANIFESTS: &str = ".manifests.json";

pub fn recover_interrupted_removals(root: &Path) -> Result<bool, String> {
    let mut recovered = false;
    for kind in ["blocks", "doors"] {
        ensure_no_symlink_along(root, Path::new(kind))?;
        let entries = match fs::read_dir(root.join(kind)) {
            Ok(entries) => entries,
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("부품 폴더 읽기 실패: {err}")),
        };
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let filename = entry.file_name();
            let Some(stem) = filename.to_str().and_then(|s| s.strip_prefix(".remove-")) else { continue };
            let (name, committed) = stem.strip_prefix("done-").map_or((stem, false), |s| (s, true));
            if validate_unit_name(name) {
                recover_removal(root, kind, name, &entry.path(), committed)?;
                recovered = true;
            }
        }
    }
    Ok(recovered)
}

fn recover_removal(root: &Path, kind: &str, name: &str, staging: &Path, committed: bool) -> Result<(), String> {
    let unit_rel = Path::new(kind).join(name);
    ensure_no_symlink_along(root, &unit_rel)?;
    ensure_no_symlink_along(root, staging.strip_prefix(root).map_err(|e| e.to_string())?)?;
    let unit = root.join(unit_rel);
    let saved = staging.join(name);
    let journal = staging.join(REMOVE_MANIFESTS);
    for child in fs::read_dir(staging).map_err(|e| format!("부품 보관 폴더 읽기 실패: {e}"))? {
        let child = child.map_err(|e| e.to_string())?;
        let ty = child.file_type().map_err(|e| e.to_string())?;
        if !((child.path() == saved && ty.is_dir()) || (child.path() == journal && ty.is_file())) {
            return Err(format!("알 수 없는 부품 보관 항목: {}", child.path().display()));
        }
    }
    let has_saved = saved.try_exists().map_err(|e| e.to_string())?;
    let has_journal = journal.try_exists().map_err(|e| e.to_string())?;
    if !committed && !has_saved && has_journal && !unit.is_dir() {
        return Err(format!("복구할 부품 원본이 없어 기록을 보존했습니다: {kind}/{name}"));
    }
    if !committed && has_saved {
        if unit.try_exists().map_err(|e| e.to_string())? {
            return Err(format!("원본과 보관된 부품이 모두 남아 있습니다: {kind}/{name}"));
        }
        crate::snapshot::validate_backup_tree(&saved)?;
        if has_journal {
            let bytes = fs::read(&journal).map_err(|e| e.to_string())?;
            let (app, lock) = serde_json::from_slice(&bytes).map_err(|e| format!("부품 복구 기록 오류: {e}"))?;
            restore_unit_manifests(root, &UnitManifestBackup { app, lock })?;
        } else {
            let original = unit_change_manifest(root)?;
            let lines: Vec<_> = original.app.lines().collect();
            let connected = ["[dependencies]", "[dev-dependencies]"]
                .iter().any(|header| has_dependency(&lines, header, name));
            if !connected {
                update_unit_dependency(root, &original, Ok(()))?;
                let done = staging.with_file_name(format!(".remove-done-{name}"));
                if fs::symlink_metadata(&done).is_ok() {
                    return Err(format!("부품 제거 완료 기록이 이미 있습니다: {}", done.display()));
                }
                fs::rename(staging, &done).map_err(|e| format!("제거 완료 기록 실패: {e}"))?;
                return fs::remove_dir_all(done).map_err(|e| format!("부품 보관 폴더 정리 실패: {e}"));
            }
        }
        fs::rename(&saved, &unit).map_err(|e| format!("부품 복구 실패: {e}"))?;
    }
    fs::remove_dir_all(staging).map_err(|e| format!("부품 보관 폴더 정리 실패: {e}"))
}

fn read_run_output(mut pipe: impl Read) -> io::Result<String> {
    const LIMIT: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    pipe.by_ref().take(LIMIT).read_to_end(&mut bytes)?;
    let omitted = io::copy(&mut pipe, &mut io::sink())?;
    let mut output = String::from_utf8_lossy(&bytes).into_owned();
    if omitted > 0 || output.len() > LIMIT as usize {
        output.truncate(output.floor_char_boundary(LIMIT as usize));
        output.push_str("\n...(출력이 1MB를 넘어 잘렸습니다)");
    }
    Ok(output)
}

pub fn run_app(root: &Path, args: &[String], stdin_text: &str) -> RunResult {
    let mut cmd = clean_command("cargo", root);
    cmd.args(["run", "-q", "-p", "app", "--"]);
    for arg in args {
        cmd.arg(arg);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.stdin(Stdio::piped());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            return RunResult {
                exit_code: 1,
                stdout: String::new(),
                stderr: format!("프로그램을 실행하지 못했습니다: {err}"),
                timed_out: false,
            };
        }
    };

    let deadline = Instant::now() + Duration::from_secs(30);
    let mut stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let input = stdin_text.to_owned();
    thread::spawn(move || stdin.write_all(input.as_bytes()));
    let stdout = thread::spawn(move || read_run_output(stdout));
    let stderr = thread::spawn(move || read_run_output(stderr));
    loop {
        match child.try_wait() {
            Ok(Some(status)) if stdout.is_finished() && stderr.is_finished() => {
                let collect = |handle: thread::JoinHandle<io::Result<String>>| {
                    handle
                        .join()
                        .unwrap_or_else(|_| Err(io::Error::other("출력 읽기 중단")))
                };
                return match (collect(stdout), collect(stderr)) {
                    (Ok(stdout), Ok(stderr)) => RunResult {
                        exit_code: status.code().unwrap_or(1),
                        stdout,
                        stderr,
                        timed_out: false,
                    },
                    (Err(err), _) | (_, Err(err)) => RunResult {
                        exit_code: 1,
                        stdout: String::new(),
                        stderr: format!("실행 결과를 읽지 못했습니다: {err}"),
                        timed_out: false,
                    },
                };
            }
            Ok(_) => {
                if Instant::now() >= deadline {
                    #[cfg(unix)]
                    let _ = Command::new("/bin/kill")
                        .args(["-KILL", &format!("-{}", child.id())])
                        .stderr(Stdio::null())
                        .status();
                    #[cfg(windows)]
                    let _ = Command::new("taskkill")
                        .args(["/F", "/T", "/PID", &child.id().to_string()])
                        .stderr(Stdio::null())
                        .stdout(Stdio::null())
                        .status();
                    let _ = child.kill();
                    let _ = child.wait();
                    return RunResult {
                        exit_code: 124,
                        stdout: String::new(),
                        stderr: "실행 시간이 30초를 넘어 멈췄습니다.".to_string(),
                        timed_out: true,
                    };
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(err) => {
                return RunResult {
                    exit_code: 1,
                    stdout: String::new(),
                    stderr: format!("실행 상태 확인 실패: {err}"),
                    timed_out: false,
                };
            }
        }
    }
}

pub fn unit_to_json(unit: &UnitInfo) -> Value {
    let rules: Vec<Value> = unit
        .forbidden
        .iter()
        .map(|r| json!({ "id": r.id, "text": r.text }))
        .collect();
    json!({
        "kind": unit.kind,
        "name": unit.name,
        "rel": unit.rel,
        "role": unit.role,
        "group": unit.group,
        "doing": unit.doing,
        "input": unit.input,
        "output": unit.output,
        "forbidden": rules,
        "raw_card": unit.raw_card,
    })
}

pub fn check_to_json(check: &CheckResult) -> Value {
    let gates: Vec<Value> = check
        .gates
        .iter()
        .map(|g| {
            json!({
                "icon": g.icon,
                "name": g.name,
                "detail": g.detail,
                "status": g.status,
            })
        })
        .collect();
    json!({
        "exit_code": check.exit_code,
        "status": check.status,
        "summary": check.summary,
        "gates": gates,
        "unit_issues": check.unit_issues,
        "failed_rules": check.failed_rules,
        "raw_output": check.raw_output,
        "house_html_exists": check.house_html_exists,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 흐름_이름과_통로_시험_크레이트_이름은_같은_예약어_목록을_쓴다() {
        assert_eq!(RUST_RAW_KEYWORDS.len(), 48);
        assert!(validate_frame_rel("app/src/flows/gen.rs").is_err());
        assert_eq!(door_test_crate_name("gen"), "r#gen");
        for name in ["crate", "self", "super", "std"] {
            assert!(validate_frame_rel(&format!("app/src/flows/{name}.rs")).is_err(), "{name}");
            assert_eq!(door_test_crate_name(name), name);
        }
        assert!(validate_frame_rel("app/src/flows/order.rs").is_ok());
        assert_eq!(door_test_crate_name("order"), "order");
    }

    #[test]
    fn 실패_직전에_두_매니페스트가_변해도_정확히_복구한다() {
        let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
        let root = env::temp_dir().join(format!("blockkit_restore_manifests_{stamp}"));
        fs::create_dir_all(root.join("app")).unwrap();
        let app = root.join("app/Cargo.toml");
        let lock = root.join("Cargo.lock");
        fs::write(&app, "원본\r\n").unwrap();
        for old_lock in [None, Some("이전 잠금\r\n")] {
            if let Some(before) = old_lock { fs::write(&lock, before).unwrap(); }
            let original = unit_change_manifest(&root).unwrap();
            fs::write(&app, "수정").unwrap();
            fs::write(&lock, "갱신 중").unwrap();
            assert!(update_unit_dependency(&root, &original, Err("갱신 실패".into())).is_err());
            assert_eq!(fs::read_to_string(&app).unwrap(), "원본\r\n");
            assert_eq!(fs::read_to_string(&lock).ok().as_deref(), old_lock);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn 출력_한도는_정확히_채우거나_utf8_대체_문자가_늘어나도_지킨다() {
        const LIMIT: usize = 1024 * 1024;
        let exact = vec![b'a'; LIMIT];
        assert_eq!(read_run_output(exact.as_slice()).unwrap().as_bytes(), exact);
        let invalid = vec![0xff; LIMIT];
        let output = read_run_output(invalid.as_slice()).unwrap();
        let (captured, notice) = output.split_once('\n').unwrap();
        assert!(captured.len() <= LIMIT);
        assert_eq!(notice, "...(출력이 1MB를 넘어 잘렸습니다)");
    }

    #[test]
    fn 조립_파일의_코드에서만_온전한_부품_이름을_찾는다() {
        let source = r##"
            // example::call();
            /* outer /* nested */ example::call(); */
            let _ = r#"example::call() " use example"#;
            let _ = "example::call(); \"use example\"";
            let _ = '"';
            use input as door;
            use r#type;
            greet_long /* 동작 */ ::run();
        "##;
        assert_eq!(flow_references(source), BTreeSet::from(["input", "type", "greet_long"]));
    }

    #[test]
    fn 실패_관문의_원인만_경로와_번호에_연결한다() {
        let raw = [
            "❌ 시험: 실패 3건",
            "     실패: blocks/greet_more: n12_빈_이름을_거른다",
            "     돌지 않음: 조립(app): 전체_실행",
            "     건너뜀: doors/input: n1_입력",
            "❌ 패턴: 실패 1건",
            "     blocks/greet/src/n9_helper.rs:3 금지 사항 [N2], [N10], [N2]",
            "       설명 한 줄",
            "     README.md: app/src/flows/test.rs 참고",
            "⚠️ 의존성: 확인하지 못함",
            "     blocks/other: [N1]",
            "결과: 실패 2개",
        ].join("\n");
        let check = parse_check_output(Path::new("."), 1, &raw);
        assert_eq!(check.failed_rules["blocks/greet"], ["N10", "N2"]);
        assert_eq!(check.unit_issues["blocks/greet"].len(), 2);
        assert_eq!(check.failed_rules["blocks/greet_more"], ["N12"]);
        assert_eq!(check.failed_rules["doors/input"], ["N1"]);
        assert_eq!(check.unit_issues["app"].len(), 1);
        assert!(!check.failed_rules.contains_key("app"));
        assert!(!check.unit_issues.contains_key("blocks/other"));
    }

    #[test]
    fn 자식_명령에는_비밀_환경_변수를_물려주지_않는다() {
        let cmd = clean_command("cargo", Path::new("."));
        let envs: Vec<_> = cmd.get_envs().collect();
        assert!(envs.iter().any(|(k, v)| *k == "PATH" && v.is_some()));
        assert!(!envs.iter().any(|(k, _)| *k == "RUSTFLAGS" || *k == "AWS_SECRET_ACCESS_KEY"));
    }
}
