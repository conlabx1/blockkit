use crate::{catalog, project, snapshot};
use serde_json::{Value, json};
use std::env;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

pub struct ChatInput {
    pub provider: String,
    pub model: String,
    pub api_key: String,
    pub ollama_url: String,
    pub message: String,
    pub history: Vec<(String, String)>,
}

pub struct CardProposal {
    pub unit_rel: String,
    pub title: String,
    pub doing: String,
    pub input: String,
    pub output: String,
    pub forbidden: Vec<project::ForbiddenRule>,
    pub raw_card: String,
}

#[derive(Default)]
pub struct ChatOutcome {
    pub error: bool,
    pub reply: String,
    pub card_proposals: Vec<CardProposal>,
    pub applied_files: Vec<String>,
    pub added_catalog: Vec<String>,
    pub check_result: Option<project::CheckResult>,
    pub provider_used: String,
}

impl ChatOutcome {
    fn failed(mut self, message: String) -> Self {
        self.error = true;
        self.reply = message;
        self
    }
}

pub fn env_key_status() -> Value {
    json!({
        "anthropic": env::var("ANTHROPIC_API_KEY").map(|v| !v.trim().is_empty()).unwrap_or(false),
        "openai": env::var("OPENAI_API_KEY").map(|v| !v.trim().is_empty()).unwrap_or(false),
        "gemini": env::var("GEMINI_API_KEY").map(|v| !v.trim().is_empty()).unwrap_or(false),
        "ollama": true,
    })
}

fn resolve_key(provider: &str, provided: &str) -> String {
    if !provided.trim().is_empty() {
        return provided.trim().to_string();
    }
    let env_name = match provider {
        "anthropic" => "ANTHROPIC_API_KEY",
        "openai" => "OPENAI_API_KEY",
        "gemini" => "GEMINI_API_KEY",
        _ => return String::new(),
    };
    env::var(env_name).unwrap_or_default().trim().to_string()
}

fn default_model(provider: &str, model: &str) -> String {
    if !model.trim().is_empty() {
        return model.trim().to_string();
    }
    match provider {
        "anthropic" => "claude-sonnet-4-20250514",
        "openai" => "gpt-4o",
        "gemini" => "gemini-2.5-flash",
        "ollama" => "qwen2.5-coder:7b",
        _ => "",
    }
    .to_string()
}

fn build_system_prompt(root: &Path) -> String {
    let units = project::scan_units(root);
    let app_main = project::read_app_main(root);
    let check = project::run_check(root, true);
    let cat = catalog::list_json(root);

    let mut unit_desc = String::new();
    for u in &units {
        unit_desc.push_str(&format!("- {} ({})\n{}\n", u.rel, u.doing, u.raw_card));
    }

    format!(
        "당신은 비개발자 사용자도 쉽게 프로그램을 만들고 유지보수하게 돕는 Blockkit 내장 AI 도우미입니다.\n\
        사용자에게는 쉬운 한국어로 친절하게 답하고, 기술 용어(크레이트, Cargo, 컴파일 오류 원문 등)는 되도록 쉬운 말로 풀어서 설명하세요.\n\n\
        [Blockkit 필수 규칙]\n\
        1. blocks/<이름>/ : 계산과 판단만 담당. 화면 출력(println! 등), 파일/네트워크/환경변수/시간 직접 접근 금지. 표준 라이브러리 계산용 모듈만 사용.\n\
        2. doors/<이름>/ : 바깥(입력, 파일, 시계 등)과 닿는 통로. 실패는 Result<..., String>으로 반환.\n\
        3. app/src/main.rs : 조립만 담당. if, match, for, while, loop, else, &&, 클로저(|) 사용 금지! 통로 함수는 이름으로만 넘긴다.\n\
        4. 모든 블록·통로는 app/Cargo.toml의 [dependencies]에 `이름 = {{ path = \"../blocks/이름\" }}` 형태로 연결되어야 한다.\n\
        5. 카드(CARD.md)에는 `## 하는 일`, `## 입력`, `## 출력`, `## 금지 사항` 네 항목이 필수이며, 금지 사항은 `- [N1] 내용` 형태, 각 번호마다 `n1_한국어_설명` 이름의 `#[test]` 함수(본문에 직접 `assert!` 계열 포함)가 있어야 한다.\n\
        6. 블록 안의 `#[cfg(test)]`는 `mod tests` 바로 앞에만 붙인다. `todo!`, `unimplemented!`, `dbg!`, `unsafe` 금지.\n\n\
        [현재 프로젝트 상태]\n\
        - 점검 요약: {} (종료 코드 {})\n\
        - 현재 블록·통로:\n{}\n\
        - 현재 app/src/main.rs:\n```rust\n{}\n```\n\
        - 부품 서랍(바로 추가 가능):\n{}\n\n\
        [응답 형식 — 반드시 순수 JSON 객체 하나만 출력]\n\
        {{\n\
          \"reply\": \"사용자에게 보여줄 쉬운 한국어 답변\",\n\
          \"add_catalog\": [\"필요한 경우에만 부품 서랍 id 예: blocks/money_split\"],\n\
          \"card_proposals\": [\n\
            {{\n\
              \"unit_rel\": \"blocks/my_block\",\n\
              \"title\": \"약속 카드 제목\",\n\
              \"doing\": \"하는 일 설명\",\n\
              \"input\": \"입력 설명\",\n\
              \"output\": \"출력 설명\",\n\
              \"forbidden\": [{{\"id\": \"N1\", \"text\": \"금지 사항 설명\"}}]\n\
            }}\n\
          ],\n\
          \"file_writes\": [\n\
            {{\"path\": \"blocks/my_block/src/lib.rs\", \"content\": \"전체 파일 내용\"}}\n\
          ]\n\
        }}\n\
        주의: card_proposals는 사용자가 화면에서 '승인' 버튼을 눌러야 저장됩니다. 새 블록이나 통로를 만들 때는 Cargo.toml, src/lib.rs, app/Cargo.toml, app/src/main.rs를 file_writes에 함께 넣고, 카드 내용은 card_proposals에 넣으세요.",
        check.summary,
        check.exit_code,
        unit_desc,
        app_main,
        Value::Array(cat)
    )
}

fn curl_escape(value: &str) -> String {
    value
        .replace('\0', "")
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\r', '\n'], " ")
}

fn call_curl_json(url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Value, String> {
    let mut cfg = String::new();
    cfg.push_str(&format!("url = \"{}\"\n", curl_escape(url)));
    cfg.push_str("request = \"POST\"\n");
    cfg.push_str("silent\n");
    cfg.push_str("show-error\n");
    cfg.push_str("max-time = 90\n");
    cfg.push_str("header = \"Content-Type: application/json\"\n");
    for (k, v) in headers {
        cfg.push_str(&format!("header = \"{}: {}\"\n", curl_escape(k), curl_escape(v)));
    }

    let body_bytes = body.to_string();
    let mut curl = Command::new("curl");
    curl.args(["-q", "--proto", "=http,https", "--globoff"]);
    if url.starts_with("http://") {
        // 로컬 Ollama에는 시스템 프록시를 거치지 않고 연결한다.
        curl.args(["--noproxy", "*"]);
    }
    let mut child = curl
        .args(["-K", "-", "--data-binary", &body_bytes])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("AI 요청 도구(curl) 실행 실패: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(cfg.as_bytes())
            .map_err(|e| format!("AI 요청 설정 전달 실패: {e}"))?;
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("AI 응답 대기 실패: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("AI 연결에 실패했습니다: {}", err.trim()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(&text)
        .map_err(|e| format!("AI 응답 형식을 읽지 못했습니다: {e}"))
}

fn ollama_base_url(value: &str) -> Result<&str, String> {
    let value = value.trim();
    if value.is_empty() {
        return Ok("http://127.0.0.1:11434");
    }
    let base = value.strip_suffix('/').unwrap_or(value);
    if let Some(authority) = base.strip_prefix("http://") {
        for host in ["127.0.0.1", "localhost", "[::1]"] {
            if authority == host {
                return Ok(base);
            }
            if let Some(port) = authority
                .strip_prefix(host)
                .and_then(|suffix| suffix.strip_prefix(':'))
                && port.bytes().all(|b| b.is_ascii_digit())
                && port.parse::<u16>().is_ok()
            {
                return Ok(base);
            }
        }
    }
    Err("Ollama 주소는 http://127.0.0.1, http://localhost 또는 http://[::1]과 선택적 포트만 사용할 수 있습니다.".into())
}

fn call_model(
    provider: &str,
    model: &str,
    api_key: &str,
    ollama_url: &str,
    system: &str,
    messages: &[(String, String)],
) -> Result<String, String> {
    match provider {
        "anthropic" => {
            if api_key.is_empty() {
                return Err("Anthropic API 키가 설정되지 않았습니다. 상단 'AI 모델 설정'에서 키를 입력해 주세요.".to_string());
            }
            let msgs: Vec<Value> = messages
                .iter()
                .map(|(role, content)| {
                    json!({
                        "role": if role == "assistant" { "assistant" } else { "user" },
                        "content": content
                    })
                })
                .collect();
            let body = json!({
                "model": model,
                "max_tokens": 4096,
                "system": system,
                "messages": msgs,
            });
            let resp = call_curl_json(
                "https://api.anthropic.com/v1/messages",
                &[("x-api-key", api_key), ("anthropic-version", "2023-06-01")],
                &body,
            )?;
            if let Some(err) = resp.get("error").and_then(|e| e.get("message")).and_then(Value::as_str) {
                return Err(format!("Claude 오류: {err}"));
            }
            resp.get("content")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|item| item.get("text"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| "Claude 응답에서 답변을 찾지 못했습니다.".to_string())
        }
        "openai" => {
            if api_key.is_empty() {
                return Err("OpenAI API 키가 설정되지 않았습니다. 상단 'AI 모델 설정'에서 키를 입력해 주세요.".to_string());
            }
            let mut msgs = vec![json!({ "role": "system", "content": system })];
            for (role, content) in messages {
                msgs.push(json!({
                    "role": if role == "assistant" { "assistant" } else { "user" },
                    "content": content
                }));
            }
            let body = json!({
                "model": model,
                "messages": msgs,
                "response_format": { "type": "json_object" }
            });
            let auth = format!("Bearer {api_key}");
            let resp = call_curl_json(
                "https://api.openai.com/v1/chat/completions",
                &[("Authorization", &auth)],
                &body,
            )?;
            if let Some(err) = resp.get("error").and_then(|e| e.get("message")).and_then(Value::as_str) {
                return Err(format!("OpenAI 오류: {err}"));
            }
            resp.get("choices")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|c| c.get("message"))
                .and_then(|m| m.get("content"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| "OpenAI 응답에서 답변을 찾지 못했습니다.".to_string())
        }
        "gemini" => {
            if api_key.is_empty() {
                return Err("Gemini API 키가 설정되지 않았습니다. 상단 'AI 모델 설정'에서 키를 입력해 주세요.".to_string());
            }
            let contents: Vec<Value> = messages
                .iter()
                .map(|(role, content)| {
                    json!({
                        "role": if role == "assistant" { "model" } else { "user" },
                        "parts": [{ "text": content }]
                    })
                })
                .collect();
            let body = json!({
                "systemInstruction": { "parts": [{ "text": system }] },
                "contents": contents,
                "generationConfig": { "responseMimeType": "application/json" }
            });
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            );
            let resp = call_curl_json(&url, &[("x-goog-api-key", api_key)], &body)?;
            if let Some(err) = resp.get("error").and_then(|e| e.get("message")).and_then(Value::as_str) {
                return Err(format!("Gemini 오류: {err}"));
            }
            resp.get("candidates")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|c| c.get("content"))
                .and_then(|c| c.get("parts"))
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|p| p.get("text"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| "Gemini 응답에서 답변을 찾지 못했습니다.".to_string())
        }
        "ollama" => {
            let mut msgs = vec![json!({ "role": "system", "content": system })];
            for (role, content) in messages {
                msgs.push(json!({
                    "role": if role == "assistant" { "assistant" } else { "user" },
                    "content": content
                }));
            }
            let body = json!({
                "model": model,
                "messages": msgs,
                "stream": false,
                "format": "json"
            });
            let url = format!("{ollama_url}/api/chat");
            let resp = call_curl_json(&url, &[], &body)?;
            resp.get("message")
                .and_then(|m| m.get("content"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| "Ollama 응답에서 답변을 찾지 못했습니다.".to_string())
        }
        other => Err(format!("지원하지 않는 AI 공급자입니다: {other}")),
    }
}

fn extract_json_object(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed)
        && v.is_object()
    {
        return Some(v);
    }
    if let Some(start) = trimmed.find('{')
        && let Some(end) = trimmed.rfind('}')
        && end > start
        && let Ok(v) = serde_json::from_str::<Value>(&trimmed[start..=end])
        && v.is_object()
    {
        return Some(v);
    }
    None
}

pub fn run_chat(root: &Path, input: ChatInput) -> ChatOutcome {
    let provider = if input.provider.trim().is_empty() {
        "anthropic".to_string()
    } else {
        input.provider.trim().to_string()
    };
    let model = default_model(&provider, &input.model);
    let api_key = resolve_key(&provider, &input.api_key);
    let mut outcome = ChatOutcome {
        provider_used: format!("{provider}/{model}"),
        ..Default::default()
    };
    let ollama_url = if provider == "ollama" {
        match ollama_base_url(&input.ollama_url) {
            Ok(base) => base,
            Err(err) => return outcome.failed(err),
        }
    } else {
        ""
    };
    let system = build_system_prompt(root);

    let mut messages = input.history;
    messages.push(("user".to_string(), input.message));

    let mut snap_created = false;

    for attempt in 0..3 {
        let raw_text = match call_model(
            &provider,
            &model,
            &api_key,
            ollama_url,
            &system,
            &messages,
        ) {
            Ok(t) => t,
            Err(err) => return outcome.failed(err),
        };

        let Some(parsed) = extract_json_object(&raw_text) else {
            outcome.reply = raw_text;
            return outcome;
        };

        outcome.reply = parsed
            .get("reply")
            .and_then(Value::as_str)
            .unwrap_or("요청을 처리했습니다.")
            .to_string();

        let changes_requested = ["add_catalog", "file_writes"].into_iter().any(|key| {
            parsed
                .get(key)
                .and_then(Value::as_array)
                .is_some_and(|items| !items.is_empty())
        });
        if changes_requested && !snap_created {
            if let Err(err) = snapshot::create(root, "ai_change") {
                return outcome.failed(err);
            }
            snap_created = true;
        }

        if let Some(cat_arr) = parsed.get("add_catalog").and_then(Value::as_array) {
            for item in cat_arr {
                if let Some(id) = item.as_str()
                    && catalog::add_unit(root, id).is_ok()
                {
                    outcome.added_catalog.push(id.to_string());
                }
            }
        }

        if let Some(props) = parsed.get("card_proposals").and_then(Value::as_array) {
            outcome.card_proposals.clear();
            for prop in props {
                let unit_rel = prop
                    .get("unit_rel")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if unit_rel.is_empty() {
                    continue;
                }
                let title = prop
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or(&unit_rel)
                    .to_string();
                let doing = prop
                    .get("doing")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let inp = prop
                    .get("input")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let output = prop
                    .get("output")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let mut forbidden = Vec::new();
                if let Some(arr) = prop.get("forbidden").and_then(Value::as_array) {
                    for rule in arr {
                        let id = rule
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or("N1")
                            .to_string();
                        let text = rule
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string();
                        if !text.is_empty() {
                            forbidden.push(project::ForbiddenRule { id, text });
                        }
                    }
                }
                let raw_card = project::format_card(&doing, &inp, &output, &forbidden);
                outcome.card_proposals.push(CardProposal {
                    unit_rel,
                    title,
                    doing,
                    input: inp,
                    output,
                    forbidden,
                    raw_card,
                });
            }
        }

        let mut wrote_any = false;
        let mut need_lock_update = false;
        let mut write_errors = Vec::new();
        if let Some(writes) = parsed.get("file_writes").and_then(Value::as_array)
            && !writes.is_empty()
        {
            for w in writes {
                let Some(path) = w.get("path").and_then(Value::as_str) else {
                    continue;
                };
                let Some(content) = w.get("content").and_then(Value::as_str) else {
                    continue;
                };
                match project::write_project_file(root, path, content) {
                    Ok(()) => {
                        wrote_any = true;
                        if path.ends_with("Cargo.toml") {
                            need_lock_update = true;
                        }
                        if !outcome.applied_files.iter().any(|p| p == path) {
                            outcome.applied_files.push(path.to_string());
                        }
                    }
                    Err(e) => write_errors.push(e),
                }
            }
        }

        if need_lock_update {
            let _ = project::run_cargo_update_workspace(root);
        }

        if wrote_any || !outcome.added_catalog.is_empty() {
            let check = project::run_check(root, true);
            let failed = check.exit_code == 1;
            outcome.check_result = Some(check.clone());
            if failed && attempt < 2 {
                let snippet: String = check.raw_output.chars().take(1800).collect();
                messages.push(("assistant".to_string(), raw_text));
                messages.push((
                    "user".to_string(),
                    format!(
                        "방금 수정한 코드에서 `./check --offline` 점검이 실패했습니다. 아래 문제를 고쳐서 다시 JSON으로 답해 주세요.\n\n{snippet}"
                    ),
                ));
                continue;
            }
        }

        if !write_errors.is_empty() {
            outcome.reply.push_str("\n\n(참고: 안전 규칙상 일부 파일은 수정하지 않았습니다: ");
            outcome.reply.push_str(&write_errors.join(", "));
            outcome.reply.push(')');
        }
        break;
    }

    outcome
}

pub fn proposal_to_json(p: &CardProposal) -> Value {
    let rules: Vec<Value> = p
        .forbidden
        .iter()
        .map(|r| json!({ "id": r.id, "text": r.text }))
        .collect();
    json!({
        "unit_rel": p.unit_rel,
        "title": p.title,
        "doing": p.doing,
        "input": p.input,
        "output": p.output,
        "forbidden": rules,
        "raw_card": p.raw_card,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ollama는_로컬_주소와_포트만_받는다() {
        for base in [
            "http://127.0.0.1",
            "http://localhost:11434",
            "http://[::1]",
            "http://[::1]:11434",
        ] {
            assert_eq!(ollama_base_url(base).unwrap(), base);
            assert_eq!(ollama_base_url(&format!("{base}/")).unwrap(), base);
        }
        assert_eq!(ollama_base_url("").unwrap(), "http://127.0.0.1:11434");
        for invalid in [
            "https://localhost",
            "http://localhost:65536",
            "http://localhost:",
            "http://localhost.invalid",
            "http://127.0.0.1/path",
            "http://[::1]?query",
            "http://user@localhost",
        ] {
            assert!(ollama_base_url(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn curl_설정에서_nul을_제거하고_특수문자를_처리한다() {
        assert_eq!(curl_escape("abc\0\\\"\r\n"), "abc\\\\\\\"  ");
    }
}
