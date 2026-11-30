use serde_json::{Value, json};
use std::collections::BTreeMap;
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
    pub raw_output: String,
    pub house_html_exists: bool,
}

pub struct RunResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

pub fn cargo_env_path() -> String {
    let current = env::var("PATH").unwrap_or_default();
    let mut parts: Vec<String> = Vec::new();
    for candidate in ["/opt/homebrew/opt/rustup/bin", "/usr/local/opt/rustup/bin"] {
        if Path::new(candidate).is_dir() {
            parts.push(candidate.to_string());
        }
    }
    if let Ok(home) = env::var("HOME") {
        let cargo_bin = Path::new(&home).join(".cargo/bin");
        if cargo_bin.is_dir() {
            parts.push(cargo_bin.to_string_lossy().into_owned());
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts.join(":")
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

fn clean_rel_parts(rel_path: &str) -> Result<Vec<String>, String> {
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
                parts.push(s.to_string());
            }
            _ => return Err("상위 폴더로 나가는 경로는 허용되지 않습니다.".to_string()),
        }
    }
    if parts.is_empty() {
        return Err("비어 있는 경로입니다.".to_string());
    }
    Ok(parts)
}

fn is_allowed_code_file(parts: &[String]) -> bool {
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    match refs.as_slice() {
        ["blocks" | "doors", name, "Cargo.toml"] => validate_unit_name(name),
        ["blocks" | "doors", name, "src" | "tests", rest @ ..] => {
            validate_unit_name(name)
                && !rest.is_empty()
                && rest.last().is_some_and(|f| f.ends_with(".rs"))
        }
        ["app", "Cargo.toml"] | ["app", "src", "main.rs"] => true,
        ["app", "tests", rest @ ..] => {
            !rest.is_empty() && rest.last().is_some_and(|f| f.ends_with(".rs"))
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
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    match refs.as_slice() {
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

pub fn parse_card(raw: &str) -> (String, String, String, Vec<ForbiddenRule>) {
    let mut sections: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in raw.lines() {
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

    (
        join_section("하는 일"),
        join_section("입력"),
        join_section("출력"),
        forbidden,
    )
}

pub fn format_card(doing: &str, input: &str, output: &str, forbidden: &[ForbiddenRule]) -> String {
    let mut out = String::new();
    out.push_str("## 하는 일\n\n");
    out.push_str(if doing.trim().is_empty() {
        "설명이 아직 없습니다."
    } else {
        doing.trim()
    });
    out.push_str("\n\n## 입력\n\n");
    out.push_str(if input.trim().is_empty() {
        "없음"
    } else {
        input.trim()
    });
    out.push_str("\n\n## 출력\n\n");
    out.push_str(if output.trim().is_empty() {
        "없음"
    } else {
        output.trim()
    });
    out.push_str("\n\n## 금지 사항\n\n");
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
    out
}

pub fn scan_units(root: &Path) -> Vec<UnitInfo> {
    let mut units = Vec::new();
    for kind in ["blocks", "doors"] {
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
            let rel = format!("{kind}/{name}");
            let raw_card = fs::read_to_string(dir.join(&name).join("CARD.md")).unwrap_or_default();
            let (doing, input, output, forbidden) = parse_card(&raw_card);
            units.push(UnitInfo {
                kind: kind.to_string(),
                name,
                rel,
                doing,
                input,
                output,
                forbidden,
                raw_card,
            });
        }
    }
    units
}

pub fn watch_fingerprint(root: &Path) -> String {
    let mut files = Vec::new();
    for dir in ["blocks", "doors", "app"] {
        collect_watch_metadata(root, Path::new(dir), true, &mut files);
    }
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        ".agents/hooks.json",
        ".claude/settings.json",
        ".codex/hooks.json",
        "target/check.html",
    ] {
        let rel = Path::new(file);
        if ensure_no_symlink_along(root, rel).is_ok() {
            collect_watch_metadata(root, rel, false, &mut files);
        }
    }
    files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut hasher = DefaultHasher::new();
    files.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn collect_watch_metadata(
    root: &Path,
    rel: &Path,
    recursive: bool,
    files: &mut Vec<(PathBuf, u64, Option<SystemTime>)>,
) {
    let path = root.join(rel);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return;
    };
    if meta.is_file() {
        files.push((rel.to_owned(), meta.len(), meta.modified().ok()));
    } else if recursive
        && meta.is_dir()
        && !rel.ends_with("target")
        && let Ok(entries) = fs::read_dir(path)
    {
        for entry in entries.flatten() {
            collect_watch_metadata(root, &rel.join(entry.file_name()), true, files);
        }
    }
}

pub fn run_check(root: &Path, offline: bool) -> CheckResult {
    let mut cmd = Command::new("sh");
    cmd.arg("check");
    if offline {
        cmd.arg("--offline");
    }
    cmd.current_dir(root);
    cmd.env("PATH", cargo_env_path());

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
            raw_output: err.to_string(),
            house_html_exists: false,
        },
    }
}

fn parse_check_output(root: &Path, exit_code: i32, raw: &str) -> CheckResult {
    let mut gates = Vec::new();
    let mut summary = String::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let (icon, st) = if trimmed.starts_with("✅ ") {
            ("✅", "ok")
        } else if trimmed.starts_with("⚠️ ") {
            ("⚠️", "skip")
        } else if trimmed.starts_with("❌ ") {
            ("❌", "fail")
        } else {
            ("", "")
        };
        if !icon.is_empty() {
            let rest = trimmed.trim_start_matches(icon).trim();
            if let Some((name, detail)) = rest.split_once(':') {
                gates.push(GateStatus {
                    icon: icon.to_string(),
                    name: name.trim().to_string(),
                    detail: detail.trim().to_string(),
                    status: st.to_string(),
                });
            } else {
                gates.push(GateStatus {
                    icon: icon.to_string(),
                    name: rest.to_string(),
                    detail: String::new(),
                    status: st.to_string(),
                });
            }
        }
        if let Some(after) = trimmed.strip_prefix("결과:") {
            summary = after.trim().to_string();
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
        raw_output: raw.to_string(),
        house_html_exists,
    }
}

pub fn run_cargo_update_workspace(root: &Path) -> Result<(), String> {
    let out = Command::new("cargo")
        .args(["update", "--workspace"])
        .current_dir(root)
        .env("PATH", cargo_env_path())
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

fn unit_change_manifest(root: &Path) -> Result<String, String> {
    for path in ["Cargo.toml", "Cargo.lock"] {
        ensure_no_symlink_along(root, Path::new(path))?;
    }
    read_app_manifest(root)
}

pub(crate) fn manifest_for_new_unit(root: &Path, name: &str) -> Result<String, String> {
    let manifest = unit_change_manifest(root)?;
    let lines: Vec<_> = manifest.lines().collect();
    let already_connected = manifest_section(&lines, "[dependencies]").is_some_and(|section| {
        lines[section]
            .iter()
            .any(|line| dependency_key(line) == Some(name))
    });
    if already_connected
        || ["blocks", "doors"]
            .iter()
            .any(|kind| root.join(kind).join(name).exists())
    {
        return Err(format!("'{name}' 이름은 이미 프로젝트에서 사용 중입니다."));
    }
    Ok(manifest)
}

fn update_unit_dependency(
    root: &Path,
    original: &str,
    edit: Result<(), String>,
) -> Result<(), String> {
    if let Err(err) = edit.and_then(|()| run_cargo_update_workspace(root)) {
        let path = Path::new("app/Cargo.toml");
        ensure_no_symlink_along(root, path)?;
        if !fs::read(root.join(path)).is_ok_and(|bytes| bytes == original.as_bytes()) {
            atomic_write(&root.join(path), original)
                .map_err(|e| format!("{err}. app/Cargo.toml 복구 실패: {e}"))?;
        }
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

// 통로 통합 시험은 부품을 외부 크레이트 이름으로 호출한다.
fn door_test_crate_name(name: &str) -> String {
    match name {
        "as" | "break" | "const" | "continue" | "else" | "enum" | "extern" | "false" | "fn"
        | "for" | "if" | "impl" | "in" | "let" | "loop" | "match" | "mod" | "move" | "mut"
        | "pub" | "ref" | "return" | "static" | "struct" | "trait" | "true" | "type" | "unsafe"
        | "use" | "where" | "while" | "async" | "await" | "dyn" | "abstract" | "become" | "box"
        | "do" | "final" | "gen" | "macro" | "override" | "priv" | "try" | "typeof" | "unsized"
        | "virtual" | "yield" => format!("r#{name}"),
        _ => name.to_owned(),
    }
}

pub fn create_custom_unit(root: &Path, kind: &str, name: &str, doing: &str) -> Result<(), String> {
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
    ensure_no_symlink_along(root, Path::new(kind))?;
    ensure_no_symlink_along(root, Path::new(&rel))?;
    let unit_dir = root.join(&rel);
    let manifest = manifest_for_new_unit(root, name)?;
    fs::create_dir_all(root.join(kind)).map_err(|e| format!("폴더 생성 실패: {e}"))?;
    fs::create_dir(&unit_dir).map_err(|e| format!("부품 폴더 생성 실패: {e}"))?;
    let create = || {
        let doing = match doing.trim() {
            "" => "새 부품 설명",
            text => text,
        };
        let card = format_card(
            doing,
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
        fs::remove_dir_all(unit_dir).map_err(|e| format!("{err}. 새 부품 폴더 정리 실패: {e}"))?;
        return Err(err);
    }
    Ok(())
}

pub fn remove_unit(root: &Path, unit_rel: &str) -> Result<(), String> {
    let parts = clean_rel_parts(unit_rel)?;
    let [kind, name] = parts.as_slice() else {
        return Err("올바른 부품 경로가 아닙니다.".to_string());
    };
    if !matches!(kind.as_str(), "blocks" | "doors")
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
    fs::create_dir(&staging).map_err(|e| format!("부품 임시 보관 폴더 생성 실패: {e}"))?;
    let saved = staging.join(name);
    if let Err(err) = fs::rename(&unit_dir, &saved) {
        fs::remove_dir(&staging).map_err(|e| format!("{err}. 임시 폴더 정리 실패: {e}"))?;
        return Err(format!("부품 폴더 이동 실패: {err}"));
    }
    if let Err(err) = update_unit_dependency(root, &manifest, remove_app_dependency(root, name)) {
        fs::rename(&saved, &unit_dir)
            .map_err(|e| format!("{err}. 부품 복구 실패 ({}): {e}", saved.display()))?;
        fs::remove_dir(&staging).map_err(|e| format!("{err}. 임시 폴더 정리 실패: {e}"))?;
        return Err(err);
    }
    fs::remove_dir_all(&staging).map_err(|e| {
        format!("제거한 부품의 임시 폴더 정리 실패 ({}): {e}", staging.display())
    })
}

fn read_run_output(mut pipe: impl Read) -> io::Result<String> {
    let mut bytes = Vec::new();
    pipe.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn run_app(root: &Path, args: &[String], stdin_text: &str) -> RunResult {
    let mut cmd = Command::new("cargo");
    cmd.args(["run", "-q", "-p", "app", "--"]);
    for arg in args {
        cmd.arg(arg);
    }
    cmd.current_dir(root);
    cmd.env("PATH", cargo_env_path());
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
        "raw_output": check.raw_output,
        "house_html_exists": check.house_html_exists,
    })
}
