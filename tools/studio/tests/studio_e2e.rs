use serde_json::{Value, json};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use studio::{catalog, http, project, snapshot};

fn make_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = env::temp_dir().join(format!("blockkit_studio_test_{tag}_{nanos}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("임시 폴더 생성");
    dir
}

fn copy_dir_filtered(src: &Path, dst: &Path, skip_names: &[&str]) {
    fs::create_dir_all(dst).expect("폴더 생성");
    for entry in fs::read_dir(src).expect("폴더 읽기").flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if skip_names.iter().any(|s| *s == name_str) {
            continue;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let to = dst.join(&name);
        if ft.is_dir() {
            copy_dir_filtered(&entry.path(), &to, skip_names);
        } else if ft.is_file() {
            fs::copy(entry.path(), to).expect("파일 복사");
        }
    }
}

fn clone_blockkit_project(tag: &str) -> PathBuf {
    let src_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("blockkit 루트 찾기");
    let dst = make_temp_dir(tag);

    for dir in ["app", "blocks", "doors", ".claude", ".codex", ".agents"] {
        if src_root.join(dir).is_dir() {
            copy_dir_filtered(&src_root.join(dir), &dst.join(dir), &["target"]);
        }
    }
    copy_dir_filtered(
        &src_root.join("tools/check"),
        &dst.join("tools/check"),
        &["target"],
    );
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "check",
        "rust-toolchain.toml",
        "AGENTS.md",
        ".gitignore",
    ] {
        let p = src_root.join(file);
        if p.is_file() {
            fs::copy(p, dst.join(file)).expect("루트 파일 복사");
        }
    }
    dst
}

fn send_http(addr: std::net::SocketAddr, method: &str, path: &str, body: Option<&str>) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).expect("서버 연결");
    let payload = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream.write_all(req.as_bytes()).expect("요청 전송");
    let mut raw = String::new();
    stream.read_to_string(&mut raw).expect("응답 읽기");
    let (head, resp_body) = raw.split_once("\r\n\r\n").expect("HTTP 헤더 구분");
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    (status, resp_body.to_string())
}

#[test]
fn 안전_경계는_틀_파일과_경로_이탈_쓰기를_모두_막는다() {
    let dir = make_temp_dir("guard");
    let blocked = [
        "check",
        "studio",
        "AGENTS.md",
        "Cargo.toml",
        "tools/check/src/main.rs",
        "tools/studio/src/main.rs",
        ".claude/settings.json",
        ".codex/hooks.json",
        ".agents/hooks.json",
        "../outside.rs",
        "blocks/greet/CARD.md",
        "blocks/BadName/src/lib.rs",
        "blocks/greet/notes.txt",
    ];
    for path in blocked {
        assert!(
            project::write_project_file(&dir, path, "bad").is_err(),
            "차단되어야 하는 경로가 통과함: {path}"
        );
    }

    assert!(project::write_project_file(&dir, "blocks/greet/src/lib.rs", "pub fn ok() {}").is_ok());
    assert!(dir.join("blocks/greet/src/lib.rs").is_file());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn 부품_서랍의_모든_부품을_넣고_점검을_돌리면_실패_없이_통과한다() {
    let dir = clone_blockkit_project("catalog");
    for entry in catalog::ENTRIES {
        catalog::add_unit(&dir, entry.id).expect("부품 추가 성공");
    }
    let check = project::run_check(&dir, true);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        check.exit_code, 2,
        "오프라인 점검이 실패 없이 끝나야 합니다:\n{}",
        check.raw_output
    );
}

#[test]
fn 스냅샷을_저장하고_되돌리면_이전_내용으로_복원된다() {
    let dir = clone_blockkit_project("undo");
    let card_path = dir.join("blocks/greet/CARD.md");
    let original = fs::read_to_string(&card_path).expect("원본 카드 읽기");

    let snap = snapshot::create(&dir, "before_edit").expect("스냅샷 생성");
    project::write_card_file(&dir, "blocks/greet", "## 하는 일\n\n바뀐 내용\n").expect("카드 수정");
    let changed = fs::read_to_string(&card_path).expect("수정된 카드 읽기");
    assert_ne!(changed, original);

    snapshot::restore(&dir, Some(&snap.id)).expect("되돌리기 성공");
    let restored = fs::read_to_string(&card_path).expect("복원된 카드 읽기");
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(restored, original);
}

#[test]
fn http_서버가_상태_조회_카드_저장_실행_되돌리기_요청을_처리한다() {
    let dir = clone_blockkit_project("http");
    let listener = TcpListener::bind("127.0.0.1:0").expect("임시 포트 바인딩");
    let addr = listener.local_addr().expect("포트 확인");
    let root_clone = dir.clone();

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let r = root_clone.clone();
            thread::spawn(move || http::handle_connection(stream, &r));
        }
    });

    let (st_ui, html) = send_http(addr, "GET", "/", None);
    assert_eq!(st_ui, 200);
    assert!(html.contains("Blockkit 공방"));

    let (st_state, state_body) = send_http(addr, "GET", "/api/state", None);
    assert_eq!(st_state, 200);
    let state_json: Value = serde_json::from_str(&state_body).expect("JSON 파싱");
    assert_eq!(state_json["ok"], true);
    assert!(!state_json["state"]["units"].as_array().expect("units").is_empty());

    let (st_run, run_body) = send_http(
        addr,
        "POST",
        "/api/run",
        Some(r#"{"args":["하늘"],"stdin":""}"#),
    );
    assert_eq!(st_run, 200);
    let run_json: Value = serde_json::from_str(&run_body).expect("run JSON");
    assert_eq!(run_json["ok"], true);
    assert_eq!(run_json["result"]["exit_code"], 0);
    assert!(
        run_json["result"]["stdout"]
            .as_str()
            .unwrap_or("")
            .contains("하늘")
    );

    let orig_card = fs::read_to_string(dir.join("blocks/greet/CARD.md")).expect("원본 카드");
    let save_payload = json!({
        "unit_rel": "blocks/greet",
        "doing": "임시로 바꾼 설명",
        "input": "이름",
        "output": "인사말",
        "forbidden": [{"id":"N1","text":"빈 이름 거부"}]
    })
    .to_string();
    let (st_save, save_body) = send_http(addr, "POST", "/api/card/save", Some(&save_payload));
    assert_eq!(st_save, 200);
    let save_json: Value = serde_json::from_str(&save_body).expect("save JSON");
    assert_eq!(save_json["ok"], true);

    let (st_undo, undo_body) = send_http(addr, "POST", "/api/undo", Some("{}"));
    assert_eq!(st_undo, 200);
    let undo_json: Value = serde_json::from_str(&undo_body).expect("undo JSON");
    assert_eq!(undo_json["ok"], true);

    let after_undo = fs::read_to_string(dir.join("blocks/greet/CARD.md")).expect("복원 후 카드");
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(after_undo, orig_card);
}

#[test]
fn 하네스_세팅_api가_빠진_훅_설정을_복원하고_점검을_통과시킨다() {
    let dir = clone_blockkit_project("harness");
    let hooks_path = dir.join(".agents/hooks.json");
    fs::remove_file(&hooks_path).expect("hooks.json 삭제");

    let listener = TcpListener::bind("127.0.0.1:0").expect("임시 포트 바인딩");
    let addr = listener.local_addr().expect("포트 확인");
    let root_clone = dir.clone();

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let r = root_clone.clone();
            thread::spawn(move || http::handle_connection(stream, &r));
        }
    });

    let (st_before, before_body) = send_http(addr, "GET", "/api/state", None);
    assert_eq!(st_before, 200);
    let before_json: Value = serde_json::from_str(&before_body).expect("JSON 파싱");
    assert_eq!(before_json["state"]["check"]["exit_code"], 1);

    let (st_apply, apply_body) = send_http(
        addr,
        "POST",
        "/api/harness/setup",
        Some(r#"{"id":"antigravity"}"#),
    );
    assert_eq!(st_apply, 200);
    let apply_json: Value = serde_json::from_str(&apply_body).expect("apply JSON");
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(apply_json["ok"], true);
    assert_eq!(apply_json["state"]["check"]["exit_code"], 2);
}
