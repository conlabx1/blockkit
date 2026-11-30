use serde_json::{Value, json};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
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

struct TestServer {
    root: PathBuf,
    listener: Option<TcpListener>,
    addr: SocketAddr,
    write_lock: Arc<Mutex<()>>,
}

impl TestServer {
    fn new(root: &Path) -> Self {
        let (listener, addr) = match TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) {
            Ok(listener) => {
                let addr = listener.local_addr().expect("포트 확인");
                (Some(listener), addr)
            }
            #[cfg(unix)]
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                (None, SocketAddr::from((Ipv4Addr::LOCALHOST, 4173)))
            }
            Err(e) => panic!("임시 포트 바인딩 실패: {e}"),
        };
        Self {
            root: root.to_owned(),
            listener,
            addr,
            write_lock: Arc::default(),
        }
    }

    fn exchange(&self, request: &str) -> String {
        let lock = Arc::clone(&self.write_lock);
        thread::scope(|scope| {
            if let Some(listener) = &self.listener {
                let client = TcpStream::connect(self.addr).expect("서버 연결");
                let (server, _) = listener.accept().expect("연결 수락");
                scope.spawn(|| http::handle_connection(server, &self.root, lock));
                return exchange_request(client, request);
            }
            // TCP 포트를 열 수 없는 환경에서도 같은 HTTP 처리기에 요청 전체를 전달한다.
            #[cfg(unix)]
            {
                let (client, server) = std::os::unix::net::UnixStream::pair().expect("소켓 쌍");
                scope.spawn(|| http::handle_http(server, &self.root, self.addr.port(), lock));
                exchange_request(client, request)
            }
            #[cfg(not(unix))]
            unreachable!("TCP 연결 필요")
        })
    }
}

fn exchange_request(mut stream: impl Read + Write, request: &str) -> String {
    stream.write_all(request.as_bytes()).expect("요청 전송");
    let mut raw = String::new();
    stream.read_to_string(&mut raw).expect("응답 읽기");
    raw
}

fn send_http(server: &TestServer, method: &str, path: &str, body: Option<&str>) -> (u16, String) {
    let payload = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        server.addr,
        payload.len()
    );
    parse_response(&server.exchange(&req))
}

fn parse_response(raw: &str) -> (u16, String) {
    let (head, resp_body) = raw.split_once("\r\n\r\n").expect("HTTP 헤더 구분");
    assert!(head.lines().any(|h| h.eq_ignore_ascii_case("X-Frame-Options: DENY")));
    assert!(head.lines().any(|h| h.eq_ignore_ascii_case("X-Content-Type-Options: nosniff")));
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    (status, resp_body.to_string())
}

#[test]
fn 아키텍처_지도가_조립_흐름과_부품_연결선_및_역할_그룹을_추출한다() {
    let dir = clone_blockkit_project("architecture");
    let flow = "app/src/flows/demo_flow.rs";
    fs::create_dir_all(dir.join("app/src/flows")).unwrap();
    fs::write(dir.join(flow), "pub use greet::greet;\n").unwrap();
    let card_path = dir.join("blocks/greet/CARD.md");
    let mut card = fs::read_to_string(&card_path).unwrap();
    card.push_str("\n## 역할\n\n화면·입력\n\n## 그룹\n\n온보딩\n");
    fs::write(card_path, card).unwrap();

    let (status, body) = send_http(&TestServer::new(&dir), "GET", "/api/state", None);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(status, 200);
    let response: Value = serde_json::from_str(&body).unwrap();
    let state = &response["state"];
    let map = &state["architecture"];
    assert!(map["flows"].as_array().expect("조립 흐름").contains(
        &json!({"id":flow, "name":"demo_flow", "uses":["blocks/greet"]})
    ));
    assert!(map["edges"].as_array().expect("연결선").contains(
        &json!({"from":flow, "to":"blocks/greet"})
    ));
    let units = state["units"].as_array().unwrap();
    let greet = units.iter().find(|u| u["rel"] == "blocks/greet").unwrap();
    assert_eq!(greet["role"], "화면·입력");
    assert_eq!(greet["group"], "온보딩");
    let input = units.iter().find(|u| u["rel"] == "doors/input").unwrap();
    assert_eq!(input["role"], "외부 연결");
    assert_eq!(input["group"], "공통");
}

#[test]
fn 점검_실패가_부품과_금지_사항_번호별로_매핑된다() {
    let dir = clone_blockkit_project("failed_rule");
    let path = dir.join("blocks/greet/src/lib.rs");
    let mut source = fs::read_to_string(&path).unwrap();
    let marker = "    #[test]";
    let function = source.find("    fn n1_").expect("N1 시험");
    let start = source[..function].rfind(marker).unwrap();
    let end = function + source[function..].find(marker).expect("다음 시험");
    source.replace_range(start..end, "");
    fs::write(path, source).unwrap();

    let (status, body) = send_http(&TestServer::new(&dir), "GET", "/api/state", None);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(status, 200);
    let response: Value = serde_json::from_str(&body).unwrap();
    let check = &response["state"]["check"];
    assert_eq!(check["status"], "fail", "{}", check["raw_output"]);
    assert!(!check["unit_issues"]["blocks/greet"].as_array().expect("부품 문제").is_empty());
    assert_eq!(check["failed_rules"]["blocks/greet"], json!(["N1"]));
    assert!(check["unit_issues"].get("doors/input").is_none());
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
        "app/src/flows/demo.txt",
        "app/src/flow.rs",
    ];
    for path in blocked {
        assert!(
            project::write_project_file(&dir, path, "bad").is_err(),
            "차단되어야 하는 경로가 통과함: {path}"
        );
    }

    assert!(project::write_project_file(&dir, "blocks/greet/src/lib.rs", "pub fn ok() {}").is_ok());
    assert!(dir.join("blocks/greet/src/lib.rs").is_file());
    assert!(project::write_project_file(&dir, "app/src/flows/billing/demo.rs", "pub fn run() {}").is_ok());
    assert!(dir.join("app/src/flows/billing/demo.rs").is_file());
    assert!(project::write_card_file(&dir, "blocks/missing", "카드").is_err());
    assert!(!dir.join("blocks/missing").exists());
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
fn 새_부품을_만들고_점검을_통과한_뒤_제거할_수_있다() {
    let dir = clone_blockkit_project("custom_unit");
    let server = TestServer::new(&dir);
    let unit = dir.join("blocks/tax_calc");
    let (status, body) = send_http(
        &server,
        "POST",
        "/api/unit/create",
        Some(r#"{"kind":"blocks","name":"tax_calc","doing":"세금 계산","role":"핵심 규칙","group":"정산"}"#),
    );
    assert_eq!(status, 200, "{body}");
    let created: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(created["ok"], true);
    let card = fs::read_to_string(unit.join("CARD.md")).expect("생성된 카드");
    let card = project::parse_card("blocks", "tax_calc", card);
    assert_eq!(card.doing, "세금 계산");
    assert_eq!(card.role, "핵심 규칙");
    assert_eq!(card.group, "정산");
    assert_eq!(created["state"]["snapshots"][0]["label"], "unit_create");
    assert_eq!(created["state"]["check"]["exit_code"], 2, "{body}");

    let update = json!({
        "unit_rel": "blocks/tax_calc", "doing": card.doing, "input": card.input,
        "output": card.output, "role": "저장소", "forbidden": [{"id":"N1","text":"빈 값 거부"}]
    });
    let (status, body) = send_http(&server, "POST", "/api/card/save", Some(&update.to_string()));
    assert_eq!(status, 200, "{body}");
    let saved = project::parse_card("blocks", "tax_calc", fs::read_to_string(unit.join("CARD.md")).unwrap());
    assert_eq!(saved.role, "저장소");
    assert_eq!(saved.group, "정산", "요청에서 생략한 그룹 유지");

    let (status, body) = send_http(
        &server,
        "POST",
        "/api/unit/remove",
        Some(r#"{"unit_rel":"blocks/tax_calc"}"#),
    );
    assert_eq!(status, 200, "{body}");
    let removed: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(removed["ok"], true);
    assert!(!unit.exists());
    let manifest = fs::read_to_string(dir.join("app/Cargo.toml")).unwrap();
    assert!(!manifest.contains("tax_calc ="));
    assert_eq!(removed["state"]["snapshots"][0]["label"], "unit_remove");
    assert_eq!(removed["state"]["check"]["exit_code"], 2, "{body}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 부품_이름이_패키지_설정과_같아도_해당_의존성만_추가하고_제거한다() {
    let dir = clone_blockkit_project("unit_name");
    let manifest = dir.join("app/Cargo.toml");
    let original = fs::read_to_string(&manifest).unwrap();
    project::create_custom_unit(&dir, "doors", "name", " ", "", "").unwrap();
    let updated = fs::read_to_string(&manifest).unwrap();
    assert!(updated.contains(r#"name = { path = "../doors/name" }"#));
    assert!(dir.join("doors/name/tests/basic.rs").is_file());
    let card = fs::read_to_string(dir.join("doors/name/CARD.md")).unwrap();
    assert!(card.contains("## 역할\n\n외부 연결"));
    assert!(card.contains("## 그룹\n\n공통"));
    assert_eq!(project::parse_card("doors", "name", card).doing, "새 부품 설명");
    assert!(project::create_custom_unit(&dir, "blocks", "name", "", "", "").is_err());
    assert!(!dir.join("blocks/name").exists());
    let dev_dependencies = "\n[dev-dependencies]\n";
    let same_dependency = "  name = { path = \"../doors/name\" }\n";
    fs::write(&manifest, format!("{updated}{dev_dependencies}{same_dependency}")).unwrap();
    project::remove_unit(&dir, "doors/name").unwrap();
    assert_eq!(fs::read_to_string(manifest).unwrap(), format!("{original}{dev_dependencies}"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 통로_이름이_rust_예약어여도_금지_사항_시험이_실행된다() {
    let dir = clone_blockkit_project("keyword_door");
    project::create_custom_unit(&dir, "doors", "type", "", "", "").unwrap();
    let check = project::run_check(&dir, true);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(check.exit_code, 2, "{}", check.raw_output);
}

#[test]
fn 시험을_컴파일할_수_없는_부품_이름은_생성_전에_거절한다() {
    let dir = clone_blockkit_project("reserved_crate");
    for (kind, name) in [("blocks", "std"), ("doors", "test"), ("doors", "self")] {
        assert!(project::create_custom_unit(&dir, kind, name, "", "", "").is_err(), "{name}");
        assert!(!dir.join(kind).join(name).exists());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 다른_종류의_사용자_부품과_이름이_겹치면_서랍_부품을_추가하지_않는다() {
    let dir = clone_blockkit_project("catalog_name");
    project::create_custom_unit(&dir, "blocks", "clock", "", "", "").unwrap();
    let manifest = dir.join("app/Cargo.toml");
    let original = fs::read(&manifest).unwrap();

    assert!(catalog::add_unit(&dir, "doors/clock").is_err());
    assert!(!dir.join("doors/clock").exists());
    assert!(dir.join("blocks/clock/CARD.md").is_file());
    assert_eq!(fs::read(manifest).unwrap(), original);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 부품_연결_갱신에_실패하면_기존_부품과_의존성을_보존한다() {
    let dir = clone_blockkit_project("unit_rollback");
    let manifest = dir.join("app/Cargo.toml");
    let original = fs::read(&manifest).unwrap();
    let source = dir.join("blocks/greet/src/lib.rs");
    let contents = fs::read(&source).unwrap();
    let lock = fs::read(dir.join("Cargo.lock")).unwrap();
    fs::write(dir.join("Cargo.toml"), "[workspace").unwrap();

    assert!(project::create_custom_unit(&dir, "blocks", "tax_calc", "", "", "").is_err());
    assert!(!dir.join("blocks/tax_calc").exists());
    assert_eq!(fs::read(&manifest).unwrap(), original);
    assert!(project::remove_unit(&dir, "blocks/greet").is_err());
    assert_eq!(fs::read(source).unwrap(), contents);
    assert_eq!(fs::read(manifest).unwrap(), original);
    assert_eq!(fs::read(dir.join("Cargo.lock")).unwrap(), lock);
    fs::remove_dir_all(dir).unwrap();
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
fn 중단된_복원_백업이_남아_있으면_시작_시_자동으로_원본을_복구한다() {
    let dir = clone_blockkit_project("interrupted_restore");
    let card = dir.join("blocks/greet/CARD.md");
    let manifest = dir.join("Cargo.toml");
    let original_card = fs::read(&card).unwrap();
    let original_manifest = fs::read(&manifest).unwrap();
    let backup = dir.join(".blockkit-snapshots/.restore-backup-test");
    fs::create_dir_all(&backup).unwrap();
    fs::rename(dir.join("blocks"), backup.join("blocks")).unwrap();
    fs::rename(&manifest, backup.join("Cargo.toml")).unwrap();
    fs::write(backup.join("Cargo.lock"), "백업에만 있는 내용").unwrap();
    let current_lock = fs::read(dir.join("Cargo.lock")).unwrap();

    assert_eq!(snapshot::recover_interrupted_restore(&dir), Ok(true));
    assert_eq!(fs::read(card).unwrap(), original_card);
    assert_eq!(fs::read(manifest).unwrap(), original_manifest);
    assert_eq!(fs::read(dir.join("Cargo.lock")).unwrap(), current_lock);
    assert!(!backup.exists());

    fs::create_dir(&backup).unwrap();
    fs::write(backup.join("Cargo.lock"), "이미 복구한 백업").unwrap();
    assert_eq!(snapshot::recover_interrupted_restore(&dir), Ok(false));
    assert_eq!(fs::read(dir.join("Cargo.lock")).unwrap(), current_lock);
    assert!(!backup.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn 중단된_복원_백업과_그_안의_링크를_거부한다() {
    use std::os::unix::fs::symlink;

    let dir = make_temp_dir("restore_backup_link");
    let outside = dir.join("external");
    let backup = dir.join(".blockkit-snapshots/.restore-backup-test");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("Cargo.toml"), "원본").unwrap();
    fs::create_dir(backup.parent().unwrap()).unwrap();
    symlink(&outside, &backup).unwrap();
    assert!(snapshot::recover_interrupted_restore(&dir).is_err());
    assert!(!dir.join("Cargo.toml").exists());

    fs::remove_file(&backup).unwrap();
    fs::create_dir_all(backup.join("blocks/greet")).unwrap();
    symlink(outside.join("Cargo.toml"), backup.join("blocks/greet/CARD.md")).unwrap();
    assert!(snapshot::recover_interrupted_restore(&dir).is_err());
    assert!(!dir.join("blocks").exists());
    assert_eq!(fs::read_to_string(outside.join("Cargo.toml")).unwrap(), "원본");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 진행_중인_복원의_백업은_다른_공방이_가져가지_않는다() {
    let dir = make_temp_dir("active_restore");
    let base = dir.join(".blockkit-snapshots");
    let backup = base.join(".restore-backup-test");
    fs::create_dir_all(&backup).unwrap();
    fs::write(backup.join("Cargo.toml"), "원본").unwrap();
    let lock = fs::File::create(base.join(".restore.lock")).unwrap();
    lock.lock().unwrap();
    assert_eq!(snapshot::recover_interrupted_restore(&dir), Ok(false));
    assert!(backup.join("Cargo.toml").is_file());
    assert!(!dir.join("Cargo.toml").exists());

    drop(lock);
    assert_eq!(snapshot::recover_interrupted_restore(&dir), Ok(true));
    assert_eq!(fs::read_to_string(dir.join("Cargo.toml")).unwrap(), "원본");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn http_서버가_상태_조회_카드_저장_실행_되돌리기_요청을_처리한다() {
    let dir = clone_blockkit_project("http");
    let server = TestServer::new(&dir);

    let (st_ui, html) = send_http(&server, "GET", "/", None);
    assert_eq!(st_ui, 200);
    assert!(html.contains("Blockkit 공방"));

    let (st_state, state_body) = send_http(&server, "GET", "/api/state", None);
    assert_eq!(st_state, 200);
    let state_json: Value = serde_json::from_str(&state_body).expect("JSON 파싱");
    assert_eq!(state_json["ok"], true);
    assert!(!state_json["state"]["units"].as_array().expect("units").is_empty());
    let (status, body) = send_http(&server, "GET", "/api/watch", None);
    assert_eq!(status, 200);
    let watch: Value = serde_json::from_str(&body).expect("감시 응답");
    assert_eq!(state_json["state"]["fingerprint"], watch["fingerprint"]);

    let (st_run, run_body) = send_http(
        &server,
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
        "role": "화면·입력",
        "group": "인증",
        "forbidden": [{"id":"N1","text":"빈 이름 거부"}]
    })
    .to_string();
    let (st_save, save_body) = send_http(&server, "POST", "/api/card/save", Some(&save_payload));
    assert_eq!(st_save, 200);
    let save_json: Value = serde_json::from_str(&save_body).expect("save JSON");
    assert_eq!(save_json["ok"], true);
    let saved_card = fs::read_to_string(dir.join("blocks/greet/CARD.md")).expect("저장 직후 카드");
    assert_ne!(saved_card, orig_card);
    let saved = project::parse_card("blocks", "greet", saved_card);
    assert_eq!(saved.doing, "임시로 바꾼 설명");
    assert_eq!(saved.role, "화면·입력");
    assert_eq!(saved.group, "인증");

    let (st_undo, undo_body) = send_http(&server, "POST", "/api/undo", Some("{}"));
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

    let server = TestServer::new(&dir);

    let (st_before, before_body) = send_http(&server, "GET", "/api/state", None);
    assert_eq!(st_before, 200);
    let before_json: Value = serde_json::from_str(&before_body).expect("JSON 파싱");
    assert_eq!(before_json["state"]["check"]["exit_code"], 1);

    let (st_apply, apply_body) = send_http(
        &server,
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

#[test]
fn 동시에_저장한_카드의_각_내용이_기록된다() {
    let dir = make_temp_dir("parallel_saves");
    let server = TestServer::new(&dir);
    let card_path = Path::new("blocks/greet/CARD.md");
    fs::create_dir_all(dir.join(card_path.parent().unwrap())).unwrap();
    fs::write(dir.join(card_path), "original").unwrap();
    fs::write(dir.join("check"), "exit 0\n").unwrap();
    let changes = ["one", "two", "three", "four"];
    let gate = std::sync::Barrier::new(changes.len());
    thread::scope(|scope| {
        for version in changes {
            let server = &server;
            let gate = &gate;
            scope.spawn(move || {
                let payload = json!({"unit_rel":"blocks/greet", "raw_card":version}).to_string();
                gate.wait();
                assert_eq!(send_http(server, "POST", "/api/card/save", Some(&payload)).0, 200);
            });
        }
    });
    let mut versions = vec![fs::read_to_string(dir.join(card_path)).unwrap()];
    for snapshot in snapshot::list(&dir) {
        let stored = dir.join(".blockkit-snapshots").join(snapshot.id).join(card_path);
        versions.push(fs::read_to_string(stored).unwrap());
    }
    versions.sort();
    assert_eq!(versions, ["four", "one", "original", "three", "two"]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 감시는_프로젝트_파일의_변경을_찾고_점검은_실행하지_않는다() {
    let dir = make_temp_dir("watch");
    let server = TestServer::new(&dir);
    fs::write(dir.join("check"), "touch check_ran\n").unwrap();
    let watch = || {
        let (status, body) = send_http(&server, "GET", "/api/watch", None);
        assert_eq!(status, 200);
        let response: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(response["ok"], true);
        response["fingerprint"].as_str().unwrap().to_owned()
    };
    let mut previous = watch();
    assert!(!previous.is_empty());
    for file in [
        "blocks/greet/CARD.md", "doors/input/src/lib.rs", "app/src/main.rs",
        "Cargo.toml", "Cargo.lock", ".agents/hooks.json", ".claude/settings.json",
        ".codex/hooks.json", "target/check.html",
    ] {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "first").unwrap();
        let added = watch();
        assert_ne!(added, previous, "{file}");
        fs::write(&path, "updated content").unwrap();
        previous = watch();
        assert_ne!(previous, added, "{file}");
    }
    let card = fs::File::options().write(true).open(dir.join("blocks/greet/CARD.md")).unwrap();
    card.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(1000)).unwrap();
    let touched = watch();
    assert_ne!(touched, previous);
    fs::create_dir_all(dir.join("app/target/debug")).unwrap();
    fs::write(dir.join("app/target/debug/app"), "build output").unwrap();
    fs::write(dir.join("target/other.html"), "other").unwrap();
    assert_eq!(watch(), touched);
    fs::remove_file(dir.join("target/check.html")).unwrap();
    assert_ne!(watch(), touched);
    assert!(!dir.join("check_ran").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn http_서버는_외부_출처와_일반_텍스트_쓰기를_거부한다() {
    let dir = make_temp_dir("http_headers");
    let server = TestServer::new(&dir);
    let addr = server.addr;
    for (headers, status) in [
        (format!("Host: {addr}\r\nOrigin: https://evil.example"), 403),
        (format!("Host: {addr}\r\nReferer: https://evil.example/"), 403),
        (format!("Host: localhost:{}0", addr.port()), 403),
        (format!("Host: {addr}\r\nContent-Type: text/plain"), 415),
        (format!("Host: {addr}\r\nContent-Length: 2"), 400),
        (format!("Host: {addr}\r\nTransfer-Encoding: chunked"), 400),
    ] {
        let request = format!("POST /api/card/save HTTP/1.1\r\n{headers}\r\nContent-Length: 2\r\n\r\n{{}}");
        assert_eq!(parse_response(&server.exchange(&request)).0, status, "{headers}");
    }
    assert!(!dir.join(".blockkit-snapshots").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 앱이_큰_출력을_먼저_쓰고_표준입력을_읽어도_끝까지_실행된다() {
    let dir = make_temp_dir("run_pipes");
    fs::create_dir(dir.join("src")).unwrap();
    fs::write(dir.join("Cargo.toml"), "[package]\nname='app'\nversion='0.1.0'\nedition='2024'\n").unwrap();
    fs::write(dir.join("src/main.rs"), r#"
        use std::io::{self, Read, Write};
        fn main() {
            io::stdout().write_all(&vec![b'o'; 262144]).unwrap();
            io::stderr().write_all(&vec![b'e'; 262144]).unwrap();
            let mut input = String::new();
            io::stdin().read_to_string(&mut input).unwrap();
            print!("{}", input.len());
        }
    "#).unwrap();
    let result = project::run_app(&dir, &[], &"i".repeat(262144));
    fs::remove_dir_all(dir).unwrap();
    assert!(!result.timed_out);
    assert_eq!(result.exit_code, 0);
    assert_eq!(result.stdout, format!("{}262144", "o".repeat(262144)));
    assert_eq!(result.stderr, "e".repeat(262144));
}

#[test]
fn 스냅샷_복사가_실패하면_현재_소스와_매니페스트가_복구된다() {
    let dir = make_temp_dir("restore_rollback");
    for folder in ["blocks", "doors", "app"] {
        fs::create_dir(dir.join(folder)).unwrap();
        fs::write(dir.join(folder).join("item"), "저장된 내용").unwrap();
    }
    for name in ["Cargo.toml", "Cargo.lock"] {
        fs::write(dir.join(name), "저장된 내용").unwrap();
    }
    let snap = snapshot::create(&dir, "saved").unwrap();
    let base = dir.join(".blockkit-snapshots");
    let bad_file = base.join(&snap.id).join("Cargo.lock");
    fs::remove_file(&bad_file).unwrap();
    fs::create_dir(bad_file).unwrap();
    fs::remove_dir_all(dir.join("doors")).unwrap();
    let changed = ["blocks/item", "app/item", "Cargo.toml", "Cargo.lock"];
    for name in changed {
        fs::write(dir.join(name), "현재 내용").unwrap();
    }

    assert!(snapshot::restore(&dir, Some(&snap.id)).is_err());
    for name in changed {
        assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), "현재 내용");
    }
    assert!(!dir.join("doors").exists());
    assert!(base.join(&snap.id).is_dir());
    assert!(base.join(".restore.lock").is_file());
    assert_eq!(fs::read_dir(base).unwrap().count(), 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 메타데이터가_불완전한_스냅샷은_되돌리기_목록에서_제외된다() {
    let dir = make_temp_dir("snapshot_meta");
    let saved = snapshot::create(&dir, "valid").unwrap();
    let base = dir.join(".blockkit-snapshots");
    for (id, meta) in [
        ("missing", None),
        ("broken", Some("{")),
        ("no_label", Some(r#"{"id":"no_label","created_at_ms":5}"#)),
        ("mismatch", Some(r#"{"id":"wrong","created_at_ms":5,"label":"valid"}"#)),
    ] {
        let path = base.join(id);
        fs::create_dir(&path).unwrap();
        if let Some(meta) = meta {
            fs::write(path.join("meta.json"), meta).unwrap();
        }
    }
    let listed = snapshot::list(&dir);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, saved.id);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn 링크로_연결한_스냅샷_루트와_개별_기록을_거부한다() {
    use std::os::unix::fs::symlink;

    let dir = make_temp_dir("snapshot_link");
    let outside = dir.join("external");
    let external_snap = outside.join("linked");
    fs::create_dir_all(&external_snap).unwrap();
    let meta = r#"{"id":"linked","created_at_ms":1,"label":"valid"}"#;
    fs::write(external_snap.join("meta.json"), meta).unwrap();
    let base = dir.join(".blockkit-snapshots");
    symlink(&outside, &base).unwrap();
    assert!(snapshot::list(&dir).is_empty());
    assert!(snapshot::restore(&dir, Some("linked")).is_err());
    assert!(snapshot::create(&dir, "forbidden").is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);

    fs::remove_file(&base).unwrap();
    fs::create_dir(&base).unwrap();
    symlink(&external_snap, base.join("linked")).unwrap();
    assert!(snapshot::list(&dir).is_empty());
    assert!(snapshot::restore(&dir, Some("linked")).is_err());
    fs::remove_file(base.join("linked")).unwrap();
    fs::create_dir(base.join("linked")).unwrap();
    symlink(external_snap.join("meta.json"), base.join("linked/meta.json")).unwrap();
    assert!(snapshot::list(&dir).is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn 하네스와_부품_추가는_링크를_통해_쓰지_않는다() {
    use std::os::unix::fs::symlink;
    use studio::harness;

    let dir = make_temp_dir("write_link");
    let outside = dir.join("external");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, dir.join(".agents")).unwrap();
    assert!(harness::apply(&dir, "antigravity").is_err());
    assert!(!outside.join("hooks.json").exists());

    symlink(&outside, dir.join("blocks")).unwrap();
    assert!(catalog::add_unit(&dir, "blocks/money_split").is_err());
    assert!(!outside.join("money_split").exists());

    let original = "[dependencies]\n";
    fs::write(outside.join("Cargo.toml"), original).unwrap();
    fs::create_dir(dir.join("app")).unwrap();
    symlink(outside.join("Cargo.toml"), dir.join("app/Cargo.toml")).unwrap();
    assert!(project::append_app_dependency(&dir, "doors", "clock").is_err());
    assert!(catalog::add_unit(&dir, "doors/clock").is_err());
    assert!(!dir.join("doors/clock").exists());
    assert_eq!(fs::read_to_string(outside.join("Cargo.toml")).unwrap(), original);
    fs::remove_dir_all(dir).unwrap();
}
