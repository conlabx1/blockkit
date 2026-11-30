use crate::{ai, catalog, harness, project, snapshot, ui};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;

const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

pub fn build_state_json(root: &Path, check_opt: Option<project::CheckResult>) -> Value {
    let check = check_opt.unwrap_or_else(|| project::run_check(root, true));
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
        "project_name": project_name,
        "units": units,
        "check": project::check_to_json(&check),
        "snapshots": snapshots,
        "catalog": catalog_items,
        "harnesses": harness::status(root),
        "env_keys": ai::env_key_status(),
    })
}

fn send_response(stream: &mut TcpStream, status: u16, content_type: &str, body: &[u8]) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Internal Server Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn send_json(stream: &mut TcpStream, status: u16, value: &Value) {
    let body = value.to_string();
    send_response(stream, status, "application/json; charset=utf-8", body.as_bytes());
}

fn send_err(stream: &mut TcpStream, status: u16, msg: &str) {
    send_json(stream, status, &json!({ "ok": false, "error": msg }));
}

fn read_http_request(stream: &mut TcpStream) -> Result<(String, String, Vec<u8>), (u16, String)> {
    let cloned = stream
        .try_clone()
        .map_err(|e| (500, format!("연결 읽기 실패: {e}")))?;
    let mut reader = BufReader::new(cloned);

    let mut request_line = String::new();
    let read_bytes = reader
        .read_line(&mut request_line)
        .map_err(|e| (400, format!("요청 줄 읽기 실패: {e}")))?;
    if read_bytes == 0 {
        return Err((400, "빈 요청입니다.".to_string()));
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let path = target.split('?').next().unwrap_or("/").to_string();

    let mut content_length: usize = 0;
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| (400, format!("헤더 읽기 실패: {e}")))?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("Content-Length")
        {
            content_length = v
                .trim()
                .parse::<usize>()
                .map_err(|_| (400, "잘못된 Content-Length입니다.".to_string()))?;
            if content_length > MAX_BODY_BYTES {
                return Err((413, "요청 크기가 2MB를 넘었습니다.".to_string()));
            }
        }
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader
            .read_exact(&mut body)
            .map_err(|e| (400, format!("본문 읽기 실패: {e}")))?;
    }

    Ok((method, path, body))
}

fn parse_json_body(body: &[u8]) -> Result<Value, String> {
    if body.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(body).map_err(|e| format!("JSON 형식이 올바르지 않습니다: {e}"))
}

pub fn handle_connection(mut stream: TcpStream, root: &Path) {
    let (method, path, body) = match read_http_request(&mut stream) {
        Ok(req) => req,
        Err((code, msg)) => {
            send_err(&mut stream, code, &msg);
            return;
        }
    };

    match (method.as_str(), path.as_str()) {
        ("GET", "/") => {
            send_response(&mut stream, 200, "text/html; charset=utf-8", ui::HTML.as_bytes());
        }
        ("GET", "/api/state") => {
            let state = build_state_json(root, None);
            send_json(&mut stream, 200, &json!({ "ok": true, "state": state }));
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
