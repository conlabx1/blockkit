use crate::{catalog, harness, project, snapshot, ui};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
const MAX_HEADER_BYTES: u64 = 64 * 1024;
const MAX_HEADER_LINES: usize = 100;
const IO_TIMEOUT: Duration = Duration::from_secs(10);
const BODY_TIMEOUT: Duration = Duration::from_secs(30);

type CheckCache = Option<(PathBuf, String, project::CheckResult)>;

#[derive(Default)]
struct ContextState {
    current_root: Option<PathBuf>,
    check_cache: CheckCache,
    saved_projects: Vec<PathBuf>,
}

pub struct AppContext {
    state: Mutex<ContextState>,
    registry_path: Option<PathBuf>,
    token: String,
    handoff: Mutex<Option<PathBuf>>,
}

impl Default for AppContext {
    fn default() -> Self {
        Self::with_registry(None)
    }
}

fn new_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).expect("운영체제 난수로 공방 토큰을 만들지 못했습니다.");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn same_token(given: &str, expected: &str) -> bool {
    given.len() == expected.len()
        && given.bytes().zip(expected.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_file())
}

fn is_regular_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir())
}

fn is_valid_blockkit_project(dir: &Path) -> bool {
    is_regular_dir(dir)
        && (is_regular_file(&dir.join("check")) || is_regular_file(&dir.join("check.cmd")))
        && is_regular_dir(&dir.join("tools/check"))
        && is_regular_file(&dir.join("Cargo.toml"))
        && is_regular_dir(&dir.join("app"))
}

fn canonical_root(path: &Path) -> PathBuf {
    let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(windows)]
    if let Some(raw) = canon.to_str()
        && let Some(rest) = raw.strip_prefix(r"\\?\")
        && rest.as_bytes().get(1) == Some(&b':')
    {
        return PathBuf::from(rest);
    }
    canon
}

fn resolve_project_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("프로젝트 폴더 경로를 입력해 주세요.".into());
    }
    let expanded = if trimmed == "~" {
        project::home_dir().ok_or_else(|| "홈 폴더를 찾지 못했습니다.".to_string())?
    } else if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        let home = project::home_dir().ok_or_else(|| "홈 폴더를 찾지 못했습니다.".to_string())?;
        home.join(rest)
    } else {
        PathBuf::from(trimmed)
    };
    let canon = fs::canonicalize(&expanded)
        .map_err(|_| format!("폴더를 찾을 수 없습니다: {trimmed}"))?;
    let canon = canonical_root(&canon);
    if !is_valid_blockkit_project(&canon) {
        return Err("유효한 blockkit 프로젝트 폴더가 아닙니다 (check, tools/check, Cargo.toml, app 필요).".into());
    }
    Ok(canon)
}

fn discover_projects(active_root: &Path, saved: &[PathBuf]) -> Vec<Value> {
    let active_canon = fs::canonicalize(active_root).unwrap_or_else(|_| active_root.to_path_buf());
    let mut paths = BTreeSet::new();
    paths.insert(active_canon.clone());
    if let Some(parent) = active_canon.parent()
        && let Ok(entries) = fs::read_dir(parent)
    {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            if is_valid_blockkit_project(&path) {
                paths.insert(fs::canonicalize(&path).unwrap_or(path));
            }
        }
    }
    for path in saved {
        if is_valid_blockkit_project(path) {
            paths.insert(fs::canonicalize(path).unwrap_or_else(|_| path.clone()));
        }
    }
    let mut items: Vec<(String, String, bool)> = paths
        .into_iter()
        .map(|path| {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("blockkit")
                .to_string();
            let active = path == active_canon;
            (name, path.display().to_string(), active)
        })
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    items
        .into_iter()
        .map(|(name, path, active)| json!({ "name": name, "path": path, "active": active }))
        .collect()
}

fn save_registry(registry_path: Option<&Path>, saved: &[PathBuf]) {
    let Some(path) = registry_path else {
        return;
    };
    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let list: Vec<String> = saved.iter().map(|p| p.display().to_string()).collect();
    let Ok(bytes) = serde_json::to_vec_pretty(&list) else {
        return;
    };
    let tmp = parent.join(format!(".projects-{}.tmp", std::process::id()));
    if fs::write(&tmp, bytes).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
    let _ = fs::remove_file(&tmp);
}

fn checked_state(
    root: &Path,
    cache: &mut CheckCache,
    saved: &[PathBuf],
    force_check: Option<bool>,
) -> Value {
    let (before, inputs) = project::watch_fingerprints(root);
    let (_, fingerprint, check) = match cache {
        Some(entry) if force_check.is_none() && entry.0 == root && entry.1 == before => entry,
        _ => {
            let check = project::run_check(root, force_check.unwrap_or(false));
            let (after, new_inputs) = project::watch_fingerprints(root);
            let fp = if inputs == new_inputs { after } else { before };
            cache.insert((root.to_path_buf(), fp, check))
        }
    };
    let units = project::scan_units(root);
    let snapshots: Vec<Value> = snapshot::list(root)
        .iter()
        .map(snapshot::meta_to_json)
        .collect();
    let catalog_items = catalog::list_json(root);
    let project_name = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("blockkit");

    json!({
        "fingerprint": fingerprint,
        "project_name": project_name,
        "project_root": canonical_root(root).display().to_string(),
        "projects": discover_projects(root, saved),
        "architecture": project::scan_architecture(root, &units),
        "units": units.iter().map(project::unit_to_json).collect::<Vec<_>>(),
        "check": project::check_to_json(check),
        "snapshots": snapshots,
        "catalog": catalog_items,
        "harnesses": harness::status(root),
    })
}

fn send_response(stream: &mut impl Write, status: u16, content_type: &str, body: &[u8]) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nContent-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'\r\nX-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn send_json(stream: &mut impl Write, status: u16, value: &Value) {
    let body = value.to_string();
    send_response(stream, status, "application/json; charset=utf-8", body.as_bytes());
}

fn send_err(stream: &mut impl Write, status: u16, msg: &str) {
    send_json(stream, status, &json!({ "ok": false, "error": msg }));
}

type HttpError = (u16, String);

fn read_head_line(reader: &mut impl BufRead) -> Result<String, HttpError> {
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| (400, format!("요청 헤더 읽기 실패: {e}")))?;
    if line.pop() != Some('\n') {
        return Err((400, "요청 헤더가 끝나지 않았거나 64KB를 넘었습니다.".into()));
    }
    if line.ends_with('\r') {
        line.pop();
    }
    Ok(line)
}

fn read_request_head(
    reader: &mut impl BufRead,
    port: u16,
    token: &str,
) -> Result<(String, String, usize), HttpError> {
    let mut head = reader.take(MAX_HEADER_BYTES);
    let request_line = read_head_line(&mut head)?;
    let mut parts = request_line.split_ascii_whitespace();
    let (Some(method), Some(target), Some("HTTP/1.0" | "HTTP/1.1"), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err((400, "요청 줄이 올바르지 않습니다.".into()));
    };
    let allowed_hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    let local_host = |host: &str| allowed_hosts.iter().any(|h| h.eq_ignore_ascii_case(host));
    let mut has_host = false;
    let mut token_ok = None;
    let mut content_length = None;
    for count in 0..=MAX_HEADER_LINES {
        let line = read_head_line(&mut head)?;
        if line.is_empty() {
            break;
        }
        if count == MAX_HEADER_LINES {
            return Err((400, "요청 헤더가 100줄을 넘었습니다.".into()));
        }
        let (key, value) = line
            .split_once(':')
            .filter(|(k, _)| {
                !k.is_empty() && !k.bytes().any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
            })
            .ok_or_else(|| (400, "잘못된 요청 헤더입니다.".to_string()))?;
        let value = value.trim_matches([' ', '\t']);
        if key.eq_ignore_ascii_case("Content-Length") {
            if content_length.is_some() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err((400, "잘못되거나 중복된 Content-Length입니다.".into()));
            }
            let length = value
                .parse::<usize>()
                .map_err(|_| (400, "잘못된 Content-Length입니다.".to_string()))?;
            if length > MAX_BODY_BYTES {
                return Err((413, "요청 크기가 2MB를 넘었습니다.".into()));
            }
            content_length = Some(length);
        } else if key.eq_ignore_ascii_case("Transfer-Encoding") {
            return Err((400, "Transfer-Encoding을 지원하지 않습니다.".into()));
        } else if key.eq_ignore_ascii_case("Host") {
            if has_host || !local_host(value) {
                return Err((403, "허용되지 않은 Host입니다.".into()));
            }
            has_host = true;
        } else if key.eq_ignore_ascii_case("X-Studio-Token") {
            token_ok = Some(token_ok.is_none() && same_token(value, token));
        } else if key.eq_ignore_ascii_case("Origin") || key.eq_ignore_ascii_case("Referer") {
            let origin = value.strip_prefix("http://").unwrap_or("");
            let authority = if key.eq_ignore_ascii_case("Referer") {
                origin.split(['/', '?', '#']).next().unwrap_or("")
            } else {
                origin
            };
            if !local_host(authority) {
                return Err((403, "외부 페이지의 요청을 허용하지 않습니다.".into()));
            }
        } else if method == "POST" && key.eq_ignore_ascii_case("Content-Type") {
            let mime = value.split(';').next().unwrap_or("").trim();
            if !mime.eq_ignore_ascii_case("application/json") {
                return Err((415, "application/json 형식으로 보내 주세요.".into()));
            }
        }
    }
    if !has_host {
        return Err((403, "로컬 Host 헤더가 필요합니다.".into()));
    }
    let path = target.split('?').next().unwrap_or(target);
    if path.starts_with("/api/") && token_ok != Some(true) {
        return Err((403, "공방 토큰이 없거나 맞지 않습니다. 터미널에 찍힌 주소로 공방을 다시 열어 주세요.".into()));
    }
    Ok((method.to_string(), path.to_string(), content_length.unwrap_or(0)))
}

struct TimedReader<'a, R> {
    stream: &'a mut R,
    set_timeout: fn(&R, Option<Duration>) -> io::Result<()>,
    header_deadline: Option<Instant>,
}

impl<R: Read> Read for TimedReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let timeout = match self.header_deadline {
            Some(deadline) => deadline.checked_duration_since(Instant::now())
                .filter(|remaining| !remaining.is_zero())
                .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "요청 헤더 시간 초과"))?,
            None => IO_TIMEOUT,
        };
        (self.set_timeout)(self.stream, Some(timeout))?;
        self.stream.read(buf)
    }
}

fn read_http_request<R: Read>(
    stream: &mut R,
    port: u16,
    token: &str,
    set_timeout: fn(&R, Option<Duration>) -> io::Result<()>,
) -> Result<(String, String, Vec<u8>), HttpError> {
    let deadline = Instant::now() + IO_TIMEOUT;
    let mut reader = BufReader::new(TimedReader { stream, set_timeout, header_deadline: Some(deadline) });
    let (method, path, length) = read_request_head(&mut reader, port, token)?;
    if Instant::now() >= deadline {
        return Err((400, "요청 헤더 시간 초과".into()));
    }
    reader.get_mut().header_deadline = Some(Instant::now() + BODY_TIMEOUT);
    let mut body = vec![0u8; length];
    reader
        .read_exact(&mut body)
        .map_err(|e| (400, format!("본문 읽기 실패: {e}")))?;
    Ok((method, path, body))
}

fn parse_json_body(body: &[u8]) -> Result<Value, String> {
    if body.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(body).map_err(|e| format!("JSON 형식이 올바르지 않습니다: {e}"))
}

fn project_file_lock(root: &Path) -> Result<snapshot::FileLock, HttpError> {
    let dir = Path::new(snapshot::SNAPSHOT_DIR);
    let lock = dir.join(".studio.lock");
    project::ensure_no_symlink_along(root, &lock).map_err(|e| (500, e))?;
    fs::create_dir_all(root.join(dir)).map_err(|e| (500, e.to_string()))?;
    let path = root.join(lock);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match snapshot::try_file_lock(&path).map_err(|e| (500, e))? {
            Some(lock) => return Ok(lock),
            None if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(25));
            }
            None => return Err((503, "다른 공방에서 프로젝트를 사용 중입니다.".into())),
        }
    }
}

fn recover_project(root: &Path) -> Result<(), String> {
    snapshot::recover_interrupted_restore(root)?;
    project::recover_interrupted_removals(root)?;
    Ok(())
}

pub fn startup_recovery(root: &Path) -> Result<(), String> {
    let _file_lock = project_file_lock(root).map_err(|(_, msg)| msg)?;
    recover_project(root)
}

impl AppContext {
    pub fn with_registry(registry_path: Option<PathBuf>) -> Self {
        let saved_projects = registry_path
            .as_deref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
            .map(|list| {
                list.into_iter()
                    .filter_map(|item| resolve_project_path(&item).ok())
                    .collect()
            })
            .unwrap_or_default();
        Self {
            state: Mutex::new(ContextState {
                saved_projects,
                ..ContextState::default()
            }),
            registry_path,
            token: new_token(),
            handoff: Mutex::new(None),
        }
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn handoff_page(&self, url: &str) -> io::Result<PathBuf> {
        let page = std::env::temp_dir().join(format!("blockkit-studio-{}.html", &new_token()[..16]));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let html = format!("<!doctype html><meta charset=\"utf-8\"><script>location.replace(\"{url}\")</script>");
        options.open(&page)?.write_all(html.as_bytes())?;
        if let Ok(mut handoff) = self.handoff.lock() {
            *handoff = Some(page.clone());
        }
        Ok(page)
    }

    fn active_root(&self, fallback: &Path) -> Result<PathBuf, HttpError> {
        let state = self.state.lock()
            .map_err(|_| (500, "프로젝트의 쓰기 잠금을 얻지 못했습니다.".to_string()))?;
        Ok(state.current_root.clone().unwrap_or_else(|| fallback.to_path_buf()))
    }

    fn with_project(
        &self,
        fallback_root: &Path,
        action: impl FnOnce(&Path, &mut CheckCache, &[PathBuf]) -> Result<Value, HttpError>,
    ) -> Result<Value, HttpError> {
        let mut state = self.state.lock()
            .map_err(|_| (500, "프로젝트의 쓰기 잠금을 얻지 못했습니다.".to_string()))?;
        let active_root = state.current_root.clone().unwrap_or_else(|| fallback_root.to_path_buf());
        let _file_lock = project_file_lock(&active_root)?;
        recover_project(&active_root).map_err(|e| (500, e))?;
        let ContextState { check_cache, saved_projects, .. } = &mut *state;
        action(&active_root, check_cache, saved_projects)
    }

    fn switch_project(&self, raw_path: &str) -> Result<Value, HttpError> {
        let target = resolve_project_path(raw_path).map_err(|e| (400, e))?;
        let mut state = self.state.lock()
            .map_err(|_| (500, "프로젝트의 쓰기 잠금을 얻지 못했습니다.".to_string()))?;
        let _file_lock = project_file_lock(&target)?;
        recover_project(&target).map_err(|e| (500, e))?;
        state.current_root = Some(target.clone());
        if !state.saved_projects.iter().any(|p| p == &target) {
            state.saved_projects.push(target.clone());
            save_registry(self.registry_path.as_deref(), &state.saved_projects);
        }
        let ContextState { check_cache, saved_projects, .. } = &mut *state;
        Ok(json!({
            "ok": true,
            "state": checked_state(&target, check_cache, saved_projects, Some(false)),
        }))
    }
}

pub fn reject_busy(mut stream: TcpStream) {
    if stream.set_write_timeout(Some(IO_TIMEOUT)).is_ok() {
        send_err(&mut stream, 503, "연결이 많습니다. 잠시 뒤 다시 시도해 주세요.");
    }
}

pub fn handle_connection(mut stream: TcpStream, root: &Path, context: &AppContext) {
    if let Err(e) = stream.set_write_timeout(Some(IO_TIMEOUT)) {
        return send_err(&mut stream, 500, &format!("연결 제한 시간 설정 실패: {e}"));
    }
    let port = match stream.local_addr() {
        Ok(addr) => addr.port(),
        Err(e) => return send_err(&mut stream, 500, &format!("서버 주소 확인 실패: {e}")),
    };
    handle_http(stream, root, port, context, TcpStream::set_read_timeout);
}

pub fn handle_http<S: Read + Write>(
    mut stream: S,
    root: &Path,
    port: u16,
    context: &AppContext,
    set_timeout: fn(&S, Option<Duration>) -> io::Result<()>,
) {
    let (method, path, body) = match read_http_request(&mut stream, port, &context.token, set_timeout) {
        Ok(req) => req,
        Err((code, msg)) => return send_err(&mut stream, code, &msg),
    };
    if path.starts_with("/api/")
        && let Some(page) = context.handoff.lock().ok().and_then(|mut handoff| handoff.take())
    {
        let _ = fs::remove_file(page);
    }

    let response = match (method.as_str(), path.as_str()) {
        ("GET", "/") => {
            return send_response(&mut stream, 200, "text/html; charset=utf-8", ui::HTML.as_bytes());
        }
        ("GET", "/studio.js") => {
            return send_response(&mut stream, 200, "application/javascript; charset=utf-8", ui::JS.as_bytes());
        }
        ("GET", "/api/state") => context.with_project(root, |active_root, cache, saved| {
            Ok(json!({ "ok": true, "state": checked_state(active_root, cache, saved, None) }))
        }),
        ("GET", "/api/watch") => {
            context.active_root(root).map(|active_root| {
                json!({
                    "ok": true,
                    "fingerprint": project::watch_fingerprint(&active_root),
                    "project_root": canonical_root(&active_root).display().to_string(),
                })
            })
        }
        ("POST", "/api/project/switch") => {
            parse_json_body(&body)
                .map_err(|e| (400, e))
                .and_then(|payload| {
                    context.switch_project(payload["path"].as_str().unwrap_or_default())
                })
        }
        ("POST", "/api/check" | "/api/run" | "/api/card/save" | "/api/frame/read" | "/api/frame/save"
            | "/api/catalog/add" | "/api/unit/create" | "/api/unit/remove" | "/api/harness/setup" | "/api/undo") => {
            parse_json_body(&body).map_err(|e| (400, e)).and_then(|payload| {
                context.with_project(root, |active_root, cache, saved| {
                    handle_project_action(active_root, &path, &payload, cache, saved)
                })
            })
        }
        ("GET" | "POST", _) => Err((404, "찾을 수 없는 경로입니다.".into())),
        _ => Err((405, "지원하지 않는 요청 방식입니다.".into())),
    };
    match response {
        Ok(value) => send_json(&mut stream, 200, &value),
        Err((code, msg)) => send_err(&mut stream, code, &msg),
    }
}

fn handle_project_action(
    root: &Path, path: &str, payload: &Value, cache: &mut CheckCache, saved: &[PathBuf],
) -> Result<Value, HttpError> {
    if let Some(expected) = payload["project_root"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        let active = canonical_root(root);
        let expected_path = fs::canonicalize(expected).unwrap_or_else(|_| PathBuf::from(expected));
        if expected_path != active {
            return Err((409, "다른 탭에서 프로젝트가 변경되었습니다. 화면을 새로고침한 뒤 다시 시도해 주세요.".into()));
        }
    }
    let save = |label| snapshot::create(root, label).map_err(|e| (500, e));
    let text = |field: &str| payload[field].as_str().unwrap_or_default();
    let mut response = json!({ "ok": true });
    let mut offline = false;
    match path {
        "/api/check" => {
            offline = payload["offline"].as_bool().unwrap_or(false);
        }
        "/api/run" => {
            let args: Vec<String> = payload["args"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let res = project::run_app(root, &args, text("stdin"));
            return Ok(json!({
                "ok": true,
                "result": {
                    "exit_code": res.exit_code,
                    "stdout": res.stdout,
                    "stderr": res.stderr,
                    "timed_out": res.timed_out,
                }
            }));
        }
        "/api/card/save" => {
            let unit_rel = text("unit_rel");
            let raw = text("raw_card");
            let raw_card = if !raw.trim().is_empty() {
                raw.to_string()
            } else {
                let mut forbidden = Vec::new();
                if let Some(arr) = payload["forbidden"].as_array() {
                    for rule in arr {
                        if let Some(rule_text) = rule["text"].as_str().filter(|s| !s.trim().is_empty()) {
                            forbidden.push(project::ForbiddenRule {
                                id: rule["id"].as_str().unwrap_or("N1").to_string(),
                                text: rule_text.to_string(),
                            });
                        }
                    }
                }
                let role = payload["role"].as_str();
                let group = payload["group"].as_str();
                let previous = if role.is_none() || group.is_none() {
                    project::scan_units(root).into_iter().find(|u| u.rel == unit_rel)
                } else {
                    None
                };
                let role = role.or_else(|| previous.as_ref().map(|u| u.role.as_str()));
                let group = group.or_else(|| previous.as_ref().map(|u| u.group.as_str()));
                project::format_card(
                    role.unwrap_or(""),
                    group.unwrap_or(""),
                    text("doing"),
                    text("input"),
                    text("output"),
                    &forbidden,
                )
            };
            save("card_save")?;
            project::write_card_file(root, unit_rel, &raw_card).map_err(|e| (400, e))?;
        }
        "/api/frame/read" => {
            let rel = text("rel");
            let content = project::read_frame_file(root, rel).map_err(|e| (400, e))?;
            return Ok(json!({ "ok": true, "rel": rel, "content": content }));
        }
        "/api/frame/save" => {
            let rel = text("rel");
            let Some(content) = payload["content"].as_str() else {
                return Err((400, "저장할 프레임 내용이 없습니다.".into()));
            };
            let create_only = payload["create_only"].as_bool().unwrap_or(false);
            let path = project::validate_frame_rel(rel).map_err(|e| (400, e))?;
            if create_only && root.join(&path).exists() {
                return Err((400, format!("이미 있는 조립 흐름입니다: {rel}")));
            }
            save("frame_save")?;
            project::write_frame_file(root, rel, content, create_only).map_err(|e| (400, e))?;
        }
        "/api/catalog/add" => {
            save("catalog_add")?;
            response["added"] = json!(catalog::add_unit(root, text("id")).map_err(|e| (400, e))?);
        }
        "/api/unit/create" => {
            save("unit_create")?;
            project::create_custom_unit(
                root, text("kind"), text("name"), text("doing"), text("role"), text("group"),
            ).map_err(|e| (400, e))?;
        }
        "/api/unit/remove" => {
            save("unit_remove")?;
            project::remove_unit(root, text("unit_rel")).map_err(|e| (400, e))?;
        }
        "/api/harness/setup" => {
            response["harness"] = json!(harness::apply(root, text("id")).map_err(|e| (400, e))?);
        }
        "/api/undo" => {
            let restored = snapshot::restore(root, payload["id"].as_str()).map_err(|e| (400, e))?;
            response["restored"] = snapshot::meta_to_json(&restored);
        }
        _ => return Err((404, "찾을 수 없는 경로입니다.".into())),
    }
    response["state"] = checked_state(root, cache, saved, Some(offline));
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_TOKEN: &str = "test-token";

    fn parse_request(request: &str) -> Result<(String, String, Vec<u8>), HttpError> {
        read_http_request(&mut request.as_bytes(), 4173, TEST_TOKEN, |_, _| Ok(()))
    }

    #[test]
    fn 헤더를_다시_읽을_때도_처음_기한의_남은_시간만_사용한다() {
        let budget = Duration::from_millis(500);
        let mut data: &[u8] = b"ok";
        let mut reader = TimedReader {
            stream: &mut data,
            header_deadline: Some(Instant::now() + budget),
            set_timeout: |_, remaining| {
                assert!(remaining.unwrap() <= Duration::from_millis(500));
                Ok(())
            },
        };
        let mut byte = [0];
        assert_eq!(reader.read(&mut byte).unwrap(), 1);
        reader.header_deadline = Some(Instant::now());
        assert_eq!(reader.read(&mut byte).unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert_eq!(*reader.stream, b"k");
    }

    #[test]
    fn 헤더_줄수와_바이트_한도를_적용한다() {
        let start = "GET / HTTP/1.1\r\nHost: localhost:4173\r\n";
        let request = |lines: usize| format!("{start}{}\r\n", "X: 1\r\n".repeat(lines));
        assert!(parse_request(&request(99)).is_ok());
        assert_eq!(parse_request(&request(100)).unwrap_err().0, 400);

        let remaining = MAX_HEADER_BYTES as usize - start.len() - "X: \r\n\r\n".len();
        let request = |size: usize| format!("{start}X: {}\r\n\r\n", "a".repeat(size));
        assert!(parse_request(&request(remaining)).is_ok());
        assert_eq!(parse_request(&request(remaining + 1)).unwrap_err().0, 400);
    }

    #[test]
    fn 본문_길이는_한번만_받고_전송_인코딩은_거부한다() {
        for extra in ["content-length: 0", "Transfer-Encoding: chunked"] {
            let req = format!("GET / HTTP/1.1\r\nContent-Length: 0\r\n{extra}\r\n\r\n");
            assert_eq!(parse_request(&req).unwrap_err().0, 400);
        }
    }

    #[test]
    fn 같은_출처의_페이지가_보낸_json_본문을_읽는다() {
        let req = "POST /api/undo HTTP/1.1\r\nHost: localhost:4173\r\nX-Studio-Token: test-token\r\nOrigin: http://localhost:4173\r\nReferer: http://localhost:4173/\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: 2\r\n\r\n{}";
        let (_, _, body) = parse_request(req).expect("로컬 페이지 요청 허용");
        assert_eq!(body, b"{}");
    }
}
