use crate::{ai, catalog, harness, project, snapshot, ui};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
const MAX_HEADER_BYTES: u64 = 64 * 1024;
const MAX_HEADER_LINES: usize = 100;

pub fn build_state_json(root: &Path, check_opt: Option<project::CheckResult>) -> Value {
    let check = check_opt.unwrap_or_else(|| project::run_check(root, true));
    let fingerprint = project::watch_fingerprint(root);
    let units: Vec<Value> = project::scan_units(root)
        .iter()
        .map(project::unit_to_json)
        .collect();
    let snapshots: Vec<Value> = snapshot::list(root)
        .iter()
        .map(snapshot::meta_to_json)
        .collect();
    let catalog_items = catalog::list_json(root);
    let project_name = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("blockkit")
        .to_string();

    json!({
        "fingerprint": fingerprint,
        "project_name": project_name,
        "units": units,
        "check": project::check_to_json(&check),
        "snapshots": snapshots,
        "catalog": catalog_items,
        "harnesses": harness::status(root),
        "env_keys": ai::env_key_status(),
    })
}

fn send_response(stream: &mut impl Write, status: u16, content_type: &str, body: &[u8]) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        _ => "Internal Server Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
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
        } else if method == "POST" {
            if key.eq_ignore_ascii_case("Host") {
                if has_host || !local_host(value) {
                    return Err((403, "허용되지 않은 Host입니다.".into()));
                }
                has_host = true;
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
            } else if key.eq_ignore_ascii_case("Content-Type") {
                let mime = value.split(';').next().unwrap_or("").trim();
                if !mime.eq_ignore_ascii_case("application/json") {
                    return Err((415, "application/json 형식으로 보내 주세요.".into()));
                }
            }
        }
    }
    if method == "POST" && !has_host {
        return Err((403, "로컬 Host 헤더가 필요합니다.".into()));
    }
    let path = target.split('?').next().unwrap_or(target);
    Ok((method.to_string(), path.to_string(), content_length.unwrap_or(0)))
}

fn read_http_request(
    stream: &mut impl Read,
    port: u16,
) -> Result<(String, String, Vec<u8>), HttpError> {
    let mut reader = BufReader::new(stream);
    let (method, path, length) = read_request_head(&mut reader, port)?;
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

pub fn handle_connection(mut stream: TcpStream, root: &Path, write_lock: Arc<Mutex<()>>) {
    if let Err(e) = stream.set_read_timeout(Some(Duration::from_secs(10))) {
        return send_err(&mut stream, 500, &format!("연결 제한 시간 설정 실패: {e}"));
    }
    let port = match stream.local_addr() {
        Ok(addr) => addr.port(),
        Err(e) => return send_err(&mut stream, 500, &format!("서버 주소 확인 실패: {e}")),
    };
    handle_http(stream, root, port, write_lock);
}

pub fn handle_http(
    mut stream: impl Read + Write,
    root: &Path,
    port: u16,
    write_lock: Arc<Mutex<()>>,
) {
    let (method, path, body) = match read_http_request(&mut stream, port) {
        Ok(req) => req,
        Err((code, msg)) => {
            send_err(&mut stream, code, &msg);
            return;
        }
    };

    let mutates = matches!(
        path.as_str(),
        "/api/card/save" | "/api/proposal/apply" | "/api/catalog/add"
            | "/api/undo" | "/api/harness/setup" | "/api/chat"
    );
    let _guard = if method == "POST" && mutates {
        match write_lock.lock() {
            Ok(guard) => Some(guard),
            Err(_) => return send_err(&mut stream, 500, "프로젝트의 쓰기 잠금을 얻지 못했습니다."),
        }
    } else {
        None
    };

    match (method.as_str(), path.as_str()) {
        ("GET", "/") => {
            send_response(&mut stream, 200, "text/html; charset=utf-8", ui::HTML.as_bytes());
        }
        ("GET", "/api/state") => {
            let state = build_state_json(root, None);
            send_json(&mut stream, 200, &json!({ "ok": true, "state": state }));
        }
        ("GET", "/api/watch") => {
            let fingerprint = project::watch_fingerprint(root);
            send_json(&mut stream, 200, &json!({ "ok": true, "fingerprint": fingerprint }));
        }
        ("POST", "/api/check") => {
            let payload = match parse_json_body(&body) {
                Ok(v) => v,
                Err(e) => return send_err(&mut stream, 400, &e),
            };
            let offline = payload.get("offline").and_then(Value::as_bool).unwrap_or(true);
            let check = project::run_check(root, offline);
            let state = build_state_json(root, Some(check));
            send_json(&mut stream, 200, &json!({ "ok": true, "state": state }));
        }
        ("POST", "/api/run") => {
            let payload = match parse_json_body(&body) {
                Ok(v) => v,
                Err(e) => return send_err(&mut stream, 400, &e),
            };
            let args: Vec<String> = payload
                .get("args")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let stdin_text = payload
                .get("stdin")
                .and_then(Value::as_str)
                .unwrap_or("");
            let res = project::run_app(root, &args, stdin_text);
            send_json(
                &mut stream,
                200,
                &json!({
                    "ok": true,
                    "result": {
                        "exit_code": res.exit_code,
                        "stdout": res.stdout,
                        "stderr": res.stderr,
                        "timed_out": res.timed_out,
                    }
                }),
            );
        }
        ("POST", "/api/card/save") | ("POST", "/api/proposal/apply") => {
            let payload = match parse_json_body(&body) {
                Ok(v) => v,
                Err(e) => return send_err(&mut stream, 400, &e),
            };
            let unit_rel = payload
                .get("unit_rel")
                .and_then(Value::as_str)
                .unwrap_or("");
            let raw_card = if let Some(raw) = payload.get("raw_card").and_then(Value::as_str)
                && !raw.trim().is_empty()
            {
                raw.to_string()
            } else {
                let doing = payload.get("doing").and_then(Value::as_str).unwrap_or("");
                let inp = payload.get("input").and_then(Value::as_str).unwrap_or("");
                let output = payload.get("output").and_then(Value::as_str).unwrap_or("");
                let mut forbidden = Vec::new();
                if let Some(arr) = payload.get("forbidden").and_then(Value::as_array) {
                    for rule in arr {
                        let id = rule.get("id").and_then(Value::as_str).unwrap_or("N1").to_string();
                        let text = rule.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                        if !text.trim().is_empty() {
                            forbidden.push(project::ForbiddenRule { id, text });
                        }
                    }
                }
                project::format_card(doing, inp, output, &forbidden)
            };

            if let Err(e) = snapshot::create(root, "card_save") {
                return send_err(&mut stream, 500, &e);
            }
            if let Err(e) = project::write_card_file(root, unit_rel, &raw_card) {
                return send_err(&mut stream, 400, &e);
            }
            let state = build_state_json(root, None);
            send_json(&mut stream, 200, &json!({ "ok": true, "state": state }));
        }
        ("POST", "/api/catalog/add") => {
            let payload = match parse_json_body(&body) {
                Ok(v) => v,
                Err(e) => return send_err(&mut stream, 400, &e),
            };
            let id = payload.get("id").and_then(Value::as_str).unwrap_or("");
            if let Err(e) = snapshot::create(root, "catalog_add") {
                return send_err(&mut stream, 500, &e);
            }
            let title = match catalog::add_unit(root, id) {
                Ok(t) => t,
                Err(e) => return send_err(&mut stream, 400, &e),
            };
            let state = build_state_json(root, None);
            send_json(
                &mut stream,
                200,
                &json!({ "ok": true, "added": title, "state": state }),
            );
        }
        ("POST", "/api/harness/setup") => {
            let payload = match parse_json_body(&body) {
                Ok(v) => v,
                Err(e) => return send_err(&mut stream, 400, &e),
            };
            let id = payload.get("id").and_then(Value::as_str).unwrap_or("");
            let name = match harness::apply(root, id) {
                Ok(n) => n,
                Err(e) => return send_err(&mut stream, 400, &e),
            };
            let state = build_state_json(root, None);
            send_json(
                &mut stream,
                200,
                &json!({ "ok": true, "harness": name, "state": state }),
            );
        }
        ("POST", "/api/undo") => {
            let payload = match parse_json_body(&body) {
                Ok(v) => v,
                Err(e) => return send_err(&mut stream, 400, &e),
            };
            let id = payload.get("id").and_then(Value::as_str);
            let restored = match snapshot::restore(root, id) {
                Ok(meta) => meta,
                Err(e) => return send_err(&mut stream, 400, &e),
            };
            let state = build_state_json(root, None);
            send_json(
                &mut stream,
                200,
                &json!({
                    "ok": true,
                    "restored": snapshot::meta_to_json(&restored),
                    "state": state,
                }),
            );
        }
        ("POST", "/api/chat") => {
            let payload = match parse_json_body(&body) {
                Ok(v) => v,
                Err(e) => return send_err(&mut stream, 400, &e),
            };
            let message = payload
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if message.is_empty() {
                return send_err(&mut stream, 400, "보낼 내용을 입력해 주세요.");
            }
            let provider = payload
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or("anthropic")
                .to_string();
            let model = payload
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let api_key = payload
                .get("api_key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let ollama_url = payload
                .get("ollama_url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let history: Vec<(String, String)> = payload
                .get("history")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| {
                            let role = item.get("role").and_then(Value::as_str)?;
                            let text = item.get("text").and_then(Value::as_str)?;
                            Some((role.to_string(), text.to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default();

            let outcome = ai::run_chat(
                root,
                ai::ChatInput {
                    provider,
                    model,
                    api_key,
                    ollama_url,
                    message,
                    history,
                },
            );
            if outcome.error {
                return send_json(&mut stream, 400, &json!({
                    "ok": false,
                    "error": true,
                    "reply": outcome.reply,
                }));
            }
            let proposals: Vec<Value> = outcome
                .card_proposals
                .iter()
                .map(ai::proposal_to_json)
                .collect();
            let state = build_state_json(root, outcome.check_result);
            send_json(
                &mut stream,
                200,
                &json!({
                    "ok": true,
                    "error": false,
                    "reply": outcome.reply,
                    "provider_used": outcome.provider_used,
                    "applied_files": outcome.applied_files,
                    "added_catalog": outcome.added_catalog,
                    "card_proposals": proposals,
                    "state": state,
                }),
            );
        }
        ("GET", _) | ("POST", _) => {
            send_err(&mut stream, 404, "찾을 수 없는 경로입니다.");
        }
        _ => {
            send_err(&mut stream, 405, "지원하지 않는 요청 방식입니다.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 헤더_줄수와_바이트_한도를_적용한다() {
        let start = "GET / HTTP/1.1\r\n";
        let request = |lines: usize| format!("{start}{}\r\n", "X: 1\r\n".repeat(lines));
        assert!(read_http_request(&mut request(100).as_bytes(), 4173).is_ok());
        assert_eq!(read_http_request(&mut request(101).as_bytes(), 4173).unwrap_err().0, 400);

        let remaining = MAX_HEADER_BYTES as usize - start.len() - "X: \r\n\r\n".len();
        let request = |size: usize| format!("{start}X: {}\r\n\r\n", "a".repeat(size));
        assert!(read_http_request(&mut request(remaining).as_bytes(), 4173).is_ok());
        assert_eq!(read_http_request(&mut request(remaining + 1).as_bytes(), 4173).unwrap_err().0, 400);
    }

    #[test]
    fn 본문_길이는_한번만_받고_전송_인코딩은_거부한다() {
        for extra in ["content-length: 0", "Transfer-Encoding: chunked"] {
            let req = format!("GET / HTTP/1.1\r\nContent-Length: 0\r\n{extra}\r\n\r\n");
            assert_eq!(read_http_request(&mut req.as_bytes(), 4173).unwrap_err().0, 400);
        }
    }

    #[test]
    fn 같은_출처의_페이지가_보낸_json_본문을_읽는다() {
        let req = "POST /api/undo HTTP/1.1\r\nHost: localhost:4173\r\nOrigin: http://localhost:4173\r\nReferer: http://localhost:4173/\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: 2\r\n\r\n{}";
        let (_, _, body) = read_http_request(&mut req.as_bytes(), 4173).expect("로컬 페이지 요청 허용");
        assert_eq!(body, b"{}");
    }
}
