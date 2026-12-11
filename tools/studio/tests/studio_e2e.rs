use serde_json::{Value, json};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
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

fn write_workspace(root: &Path, manifest: &str) {
    fs::create_dir_all(root.join("app")).unwrap();
    fs::write(root.join("Cargo.toml"), manifest).unwrap();
}

fn copy_project_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("폴더 생성");
    for entry in fs::read_dir(src).expect("폴더 읽기").flatten() {
        let name = entry.file_name();
        if name == "target" {
            continue;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let to = dst.join(&name);
        if ft.is_dir() {
            copy_project_dir(&entry.path(), &to);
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
            copy_project_dir(&src_root.join(dir), &dst.join(dir));
        }
    }
    copy_project_dir(&src_root.join("tools/check"), &dst.join("tools/check"));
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
    context: http::AppContext,
}

impl TestServer {
    fn new(root: &Path) -> Self {
        Self::with_context(root, http::AppContext::default())
    }

    fn with_context(root: &Path, context: http::AppContext) -> Self {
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
            context,
        }
    }

    fn exchange(&self, request: &str) -> String {
        thread::scope(|scope| {
            if let Some(listener) = &self.listener {
                let client = TcpStream::connect(self.addr).expect("서버 연결");
                let (server, _) = listener.accept().expect("연결 수락");
                scope.spawn(|| http::handle_connection(server, &self.root, &self.context));
                return exchange_request(client, request);
            }
            #[cfg(unix)]
            {
                let (client, server) = std::os::unix::net::UnixStream::pair().expect("소켓 쌍");
                scope.spawn(|| http::handle_http(server, &self.root, self.addr.port(), &self.context,
                    std::os::unix::net::UnixStream::set_read_timeout));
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
        "{method} {path} HTTP/1.1\r\nHost: {}\r\nX-Studio-Token: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        server.addr,
        server.context.token(),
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
fn 모든_조회에서_로컬_host를_한_번만_허용한다() {
    let dir = make_temp_dir("get_host");
    let server = TestServer::new(&dir);
    fs::write(dir.join("check"), "touch check_ran\n").unwrap();
    for path in ["/api/state", "/", "/api/watch"] {
        for host in [
            "Host: other.example\r\n".to_string(),
            String::new(),
            format!("Host: {0}\r\nHost: {0}\r\n", server.addr),
        ] {
            let request = format!("GET {path} HTTP/1.1\r\n{host}\r\n");
            assert_eq!(parse_response(&server.exchange(&request)).0, 403);
        }
    }
    assert!(!dir.join("check_ran").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 다른_프로세스의_프로젝트_잠금이_풀려야_복구와_점검을_실행한다() {
    let dir = make_temp_dir("studio_lock");
    let base = dir.join(".blockkit-snapshots");
    let backup = base.join(".restore-backup-test");
    fs::create_dir_all(&backup).unwrap();
    fs::write(backup.join("Cargo.toml"), "original").unwrap();
    fs::write(dir.join("check"), "touch check_ran\n").unwrap();
    let lock = fs::File::create(base.join(".studio.lock")).unwrap();
    lock.lock().unwrap();
    let server = TestServer::new(&dir);
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_studio"))
        .arg("--root").arg(&dir)
        .arg("--port").arg(server.addr.port().to_string())
        .arg("--no-open").stderr(std::process::Stdio::piped())
        .spawn().unwrap();

    assert_eq!(send_http(&server, "POST", "/api/check", None).0, 503);
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("다른 공방"));
    assert!(!dir.join("Cargo.toml").exists());
    assert!(!dir.join("check_ran").exists());

    lock.unlock().unwrap();
    assert_eq!(send_http(&server, "POST", "/api/check", None).0, 200);
    assert_eq!(fs::read_to_string(dir.join("Cargo.toml")).unwrap(), "original");
    assert!(dir.join("check_ran").is_file());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 상태_조회는_동일한_점검_결과를_재사용하고_변경과_수동_점검을_반영한다() {
    let dir = make_temp_dir("check_cache");
    fs::write(dir.join("check"), "echo ran >> calls\nmkdir -p target\ncp calls target/check.html\ncat calls\n").unwrap();
    write_workspace(&dir, "[workspace]");
    fs::create_dir_all(dir.join("blocks/greet")).unwrap();
    fs::write(dir.join("blocks/greet/CARD.md"), "one").unwrap();
    let server = TestServer::new(&dir);
    let state = |method, path, data| {
        let (status, body) = send_http(&server, method, path, data);
        assert_eq!(status, 200, "{body}");
        serde_json::from_str::<Value>(&body).unwrap()["state"]["check"]["raw_output"].clone()
    };
    let get = || state("GET", "/api/state", None);
    assert_eq!(get(), "ran\n");
    assert_eq!(get(), "ran\n");
    fs::write(dir.join("blocks/greet/CARD.md"), "changed").unwrap();
    assert_eq!(get(), "ran\n".repeat(2));
    assert_eq!(state("POST", "/api/check", None), "ran\n".repeat(3));
    assert_eq!(get(), "ran\n".repeat(3));
    let save = r#"{"unit_rel":"blocks/greet","raw_card":"saved"}"#;
    assert_eq!(state("POST", "/api/card/save", Some(save)), "ran\n".repeat(4));
    assert_eq!(get(), "ran\n".repeat(4));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 서랍_부품_연결이_실패하면_새_폴더와_의존성_변경을_되돌린다() {
    let dir = clone_blockkit_project("catalog_rollback");
    let manifest = fs::read(dir.join("app/Cargo.toml")).unwrap();
    let lock = fs::read(dir.join("Cargo.lock")).unwrap();
    fs::write(dir.join("Cargo.toml"), "[workspace").unwrap();
    assert!(catalog::add_unit(&dir, "doors/clock").is_err());
    assert!(!dir.join("doors/clock").exists());
    assert_eq!(fs::read(dir.join("app/Cargo.toml")).unwrap(), manifest);
    assert_eq!(fs::read(dir.join("Cargo.lock")).unwrap(), lock);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 하네스_교체는_이전_파일을_매번_보관하고_공방_편집을_제한한다() {
    let dir = make_temp_dir("harness_backup");
    for (name, rel) in [
        ("antigravity", ".agents/hooks.json"),
        ("claude", ".claude/settings.json"),
        ("codex", ".codex/hooks.json"),
    ] {
        let target = dir.join(rel);
        fs::create_dir(target.parent().unwrap()).unwrap();
        for old in ["first", "second"] {
            fs::write(&target, old).unwrap();
            studio::harness::apply(&dir, name).unwrap();
        }
        let mut backups: Vec<_> = fs::read_dir(dir.join(".blockkit-snapshots")).unwrap()
            .map(|entry| entry.unwrap().path().join(rel))
            .filter_map(|path| fs::read_to_string(path).ok())
            .collect();
        backups.sort();
        assert_eq!(backups, ["first", "second"]);
    }
    let config: Value = serde_json::from_slice(&fs::read(dir.join(".claude/settings.json")).unwrap()).unwrap();
    let deny = config["permissions"]["deny"].as_array().unwrap();
    for rule in ["Edit(/studio)", "Edit(/tools/studio/**)"] {
        assert!(deny.contains(&json!(rule)));
    }
    fs::remove_dir_all(dir).unwrap();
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
        &json!({"id":flow, "name":"demo_flow", "uses":["blocks/greet"], "unlinked":true})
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
fn 조립_연결은_main의_모듈_선언과_실제_참조를_확인한다() {
    let dir = make_temp_dir("flow_links");
    fs::create_dir_all(dir.join("app/src/flows")).unwrap();
    for stem in ["declared", "referred", "orphan"] {
        fs::write(dir.join(format!("app/src/flows/{stem}.rs")), "").unwrap();
    }
    let main = dir.join("app/src/main.rs");
    let flags = || {
        let map = project::scan_architecture(&dir, &[]);
        map["flows"].as_array().unwrap().iter().map(|flow| (
            flow["name"].as_str().unwrap().to_owned(), flow["unlinked"].as_bool().unwrap(),
        )).collect::<std::collections::BTreeMap<_, _>>()
    };
    fs::write(&main, "mod flows { mod declared; } fn main() { flows::referred::run(); } // flows::orphan\n").unwrap();
    let linked = flags();
    assert!(!linked["main"]);
    assert!(!linked["declared"]);
    assert!(!linked["referred"]);
    assert!(linked["orphan"]);
    fs::write(&main, "/* mod flows; */ fn main() { println!(\"mod declared; flows::orphan\"); }").unwrap();
    let linked = flags();
    assert!(linked["declared"]);
    assert!(linked["orphan"]);
    fs::write(&main, "mod flows; mod other { mod orphan; } fn main() {}").unwrap();
    assert!(flags()["declared"]);
    fs::write(dir.join("app/src/flows/mod.rs"), "pub mod declared; mod nested { pub mod child; }").unwrap();
    fs::create_dir(dir.join("app/src/flows/nested")).unwrap();
    fs::write(dir.join("app/src/flows/nested/child.rs"), "").unwrap();
    let linked = flags();
    assert!(!linked["mod"]);
    assert!(!linked["declared"]);
    assert!(!linked["child"]);
    assert!(linked["orphan"]);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn 링크_카드를_통해_프로젝트_밖_내용을_읽지_않는다() {
    use std::os::unix::fs::symlink;
    let dir = make_temp_dir("linked_card");
    let outside = make_temp_dir("outside_card");
    fs::create_dir_all(dir.join("blocks/example")).unwrap();
    fs::write(outside.join("CARD.md"), "외부 카드").unwrap();
    symlink(outside.join("CARD.md"), dir.join("blocks/example/CARD.md")).unwrap();
    symlink(&outside, dir.join("doors")).unwrap();
    assert!(project::scan_units(&dir).is_empty());
    fs::remove_dir_all(dir).unwrap();
    fs::remove_dir_all(outside).unwrap();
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
    assert!(matches!(created["state"]["check"]["exit_code"].as_i64(), Some(0 | 2)), "{body}");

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
    assert!(matches!(removed["state"]["check"]["exit_code"].as_i64(), Some(0 | 2)), "{body}");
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
fn 중단된_부품_제거는_부품과_두_매니페스트의_변경_전_상태를_복원한다() {
    let dir = clone_blockkit_project("recover_unit");
    let unit = dir.join("blocks/greet");
    let staging = dir.join("blocks/.remove-greet");
    let app = dir.join("app/Cargo.toml");
    let lock = dir.join("Cargo.lock");
    let original_app = fs::read_to_string(&app).unwrap();
    let original_lock = fs::read_to_string(&lock).unwrap();
    let original_code = fs::read(unit.join("src/lib.rs")).unwrap();
    for old_lock in [Some(original_lock.as_str()), None] {
        fs::create_dir(&staging).unwrap();
        fs::write(staging.join(".manifests.json"), json!([original_app, old_lock]).to_string()).unwrap();
        fs::rename(&unit, staging.join("greet")).unwrap();
        fs::write(&app, "변경된 매니페스트").unwrap();
        fs::write(&lock, "변경된 잠금 파일").unwrap();
        assert!(project::recover_interrupted_removals(&dir).unwrap());
        assert_eq!(fs::read_to_string(&app).unwrap(), original_app);
        assert_eq!(fs::read_to_string(&lock).ok().as_deref(), old_lock);
        assert_eq!(fs::read(unit.join("src/lib.rs")).unwrap(), original_code);
        assert!(!staging.exists());
        assert!(!project::recover_interrupted_removals(&dir).unwrap());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 이전_부품_제거_기록은_의존성이_남으면_복원하고_빠졌으면_잠금을_갱신한다() {
    let dir = clone_blockkit_project("legacy_removal");
    let unit = dir.join("doors/input");
    let staging = dir.join("doors/.remove-input");
    fs::create_dir(&staging).unwrap();
    fs::rename(&unit, staging.join("input")).unwrap();
    assert!(project::recover_interrupted_removals(&dir).unwrap());
    assert!(unit.join("CARD.md").is_file());
    assert!(!staging.exists());
    fs::create_dir(&staging).unwrap();
    fs::rename(&unit, staging.join("input")).unwrap();
    project::remove_app_dependency(&dir, "input").unwrap();
    assert!(project::recover_interrupted_removals(&dir).unwrap());
    assert!(!staging.exists());
    assert!(!unit.exists());
    assert!(!fs::read_to_string(dir.join("Cargo.lock")).unwrap().contains("name = \"input\""));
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
    assert_eq!(restored, original);
    let history = snapshot::list(&dir);
    assert_eq!(history[0].label, "before_undo");
    snapshot::restore(&dir, Some(&history[0].id)).expect("복원 직전 내용으로 되돌리기");
    assert_eq!(fs::read_to_string(card_path).unwrap(), changed);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 중단된_복원_백업이_남아_있으면_시작_시_자동으로_원본을_복구한다() {
    let dir = clone_blockkit_project("interrupted_restore");
    let card = dir.join("blocks/greet/CARD.md");
    let manifest = dir.join("Cargo.toml");
    let original_card = fs::read(&card).unwrap();
    let original_manifest = fs::read(&manifest).unwrap();
    let app = fs::read(dir.join("app/src/main.rs")).unwrap();
    let door = fs::read(dir.join("doors/input/src/lib.rs")).unwrap();
    let backup = dir.join(".blockkit-snapshots/.restore-backup-test");
    fs::create_dir_all(&backup).unwrap();
    for name in ["blocks", "doors", "app"] {
        fs::rename(dir.join(name), backup.join(name)).unwrap();
    }
    fs::rename(&manifest, backup.join("Cargo.toml")).unwrap();
    fs::rename(dir.join("Cargo.lock"), backup.join("Cargo.lock")).unwrap();
    let original_lock = fs::read(backup.join("Cargo.lock")).unwrap();
    fs::create_dir_all(card.parent().unwrap()).unwrap();
    fs::write(&card, "중간에 복원된 카드").unwrap();
    fs::write(dir.join("blocks/partial"), "중간 상태").unwrap();
    fs::create_dir(dir.join("app")).unwrap();
    fs::write(dir.join("app/partial"), "중간 상태").unwrap();
    fs::write(dir.join("Cargo.lock"), "중간에 복원된 잠금 파일").unwrap();

    assert_eq!(snapshot::recover_interrupted_restore(&dir), Ok(true));
    assert_eq!(fs::read(card).unwrap(), original_card);
    assert_eq!(fs::read(manifest).unwrap(), original_manifest);
    assert_eq!(fs::read(dir.join("app/src/main.rs")).unwrap(), app);
    assert_eq!(fs::read(dir.join("doors/input/src/lib.rs")).unwrap(), door);
    assert_eq!(fs::read(dir.join("Cargo.lock")).unwrap(), original_lock);
    assert!(!dir.join("blocks/partial").exists());
    assert!(!dir.join("app/partial").exists());
    assert!(!backup.exists());

    assert_eq!(snapshot::recover_interrupted_restore(&dir), Ok(false));
    assert_eq!(fs::read(dir.join("Cargo.lock")).unwrap(), original_lock);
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
fn 원본을_되돌리는_도중_다시_종료돼도_남은_파일과_원래_없던_항목을_복구한다() {
    let dir = make_temp_dir("resume_rollback");
    let backup = dir.join(".blockkit-snapshots/.restore-backup");
    fs::create_dir_all(backup.join(".displaced/blocks")).unwrap();
    fs::create_dir_all(backup.join(".displaced/doors")).unwrap();
    fs::create_dir_all(backup.join(".absent/app")).unwrap();
    fs::create_dir_all(backup.join("doors")).unwrap();
    fs::create_dir_all(dir.join("blocks")).unwrap();
    fs::create_dir(dir.join("app")).unwrap();
    fs::write(dir.join("blocks/value"), "되돌린 원본").unwrap();
    fs::write(backup.join("doors/value"), "통로 원본").unwrap();
    fs::write(dir.join("app/value"), "중간에 생긴 앱").unwrap();
    fs::write(dir.join("Cargo.toml"), "아직 옮기지 않은 원본").unwrap();
    assert_eq!(snapshot::recover_interrupted_restore(&dir), Ok(true));
    assert_eq!(fs::read_to_string(dir.join("blocks/value")).unwrap(), "되돌린 원본");
    assert_eq!(fs::read_to_string(dir.join("doors/value")).unwrap(), "통로 원본");
    assert_eq!(fs::read_to_string(dir.join("Cargo.toml")).unwrap(), "아직 옮기지 않은 원본");
    assert!(!dir.join("app").exists());
    assert!(!backup.exists());
    assert_eq!(snapshot::recover_interrupted_restore(&dir), Ok(false));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 완료된_복원의_백업을_정리하다_종료돼도_복원한_파일을_유지한다() {
    let dir = make_temp_dir("finished_restore");
    let finished = dir.join(".blockkit-snapshots/.restore-finished");
    fs::create_dir_all(&finished).unwrap();
    fs::write(finished.join("Cargo.toml"), "정리하다 남은 옛 설정").unwrap();
    fs::write(dir.join("Cargo.toml"), "복원된 설정").unwrap();
    assert_eq!(snapshot::recover_interrupted_restore(&dir), Ok(false));
    assert_eq!(fs::read_to_string(dir.join("Cargo.toml")).unwrap(), "복원된 설정");
    assert!(!finished.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 이전_복원기가_백업_정리_도중_종료된_경우_준비_폴더로_옮긴_원본까지_복구한다() {
    let dir = make_temp_dir("legacy_cleanup");
    let backup = dir.join(".blockkit-snapshots/.restore-backup");
    let staged = backup.join(".staged");
    fs::create_dir_all(&staged).unwrap();
    for name in ["blocks", "doors", "app"] {
        fs::create_dir(dir.join(name)).unwrap();
        fs::write(dir.join(name).join("value"), "복원본").unwrap();
        fs::create_dir(backup.join(name)).unwrap();
        fs::write(backup.join(name).join("value"), "원본").unwrap();
    }
    for name in ["Cargo.toml", "Cargo.lock"] {
        fs::write(dir.join(name), "복원본").unwrap();
        fs::write(backup.join(name), "원본").unwrap();
    }
    fs::rename(backup.join("blocks"), staged.join("blocks")).unwrap();
    assert_eq!(snapshot::recover_interrupted_restore(&dir), Ok(true));
    for name in ["blocks/value", "doors/value", "app/value", "Cargo.toml", "Cargo.lock"] {
        assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), "원본", "{name}");
    }
    assert!(!backup.exists());
    fs::create_dir_all(backup.join(".legacy-cleanup")).unwrap();
    fs::create_dir(&staged).unwrap();
    fs::rename(dir.join("blocks"), backup.join("blocks")).unwrap();
    fs::rename(dir.join("doors"), staged.join("doors")).unwrap();
    fs::rename(dir.join("app"), backup.join("app")).unwrap();
    for name in ["blocks", "doors", "app"] {
        fs::create_dir(dir.join(name)).unwrap();
        fs::write(dir.join(name).join("value"), "복원본").unwrap();
    }
    for name in ["Cargo.toml", "Cargo.lock"] {
        fs::rename(dir.join(name), backup.join(name)).unwrap();
        fs::write(dir.join(name), "복원본").unwrap();
    }
    assert_eq!(snapshot::recover_interrupted_restore(&dir), Ok(true));
    for name in ["blocks/value", "doors/value", "app/value", "Cargo.toml", "Cargo.lock"] {
        assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), "원본", "{name}");
    }
    assert!(!backup.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 이전_복원의_준비_파일과_정리_중인_원본을_구분할_수_없으면_둘_다_보존한다() {
    let dir = make_temp_dir("legacy_uncertain");
    let backup = dir.join(".blockkit-snapshots/.restore-backup");
    let staged = backup.join(".staged");
    fs::create_dir_all(staged.join("app")).unwrap();
    fs::create_dir(dir.join("app")).unwrap();
    fs::write(dir.join("app/value"), "프로젝트에 있는 파일").unwrap();
    fs::write(staged.join("app/value"), "준비 폴더에 있는 파일").unwrap();
    assert!(snapshot::recover_interrupted_restore(&dir).is_err());
    assert_eq!(fs::read_to_string(dir.join("app/value")).unwrap(), "프로젝트에 있는 파일");
    assert_eq!(fs::read_to_string(staged.join("app/value")).unwrap(), "준비 폴더에 있는 파일");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 복원_직전_없던_잠금_파일도_되돌릴_수_있고_앱이_없으면_이전_기록으로_살린다() {
    let dir = clone_blockkit_project("restore_missing");
    let snap = snapshot::create(&dir, "saved").unwrap();
    let original_lock = fs::read(dir.join("Cargo.lock")).unwrap();
    fs::remove_file(dir.join("Cargo.lock")).unwrap();
    snapshot::restore(&dir, Some(&snap.id)).unwrap();
    assert_eq!(fs::read(dir.join("Cargo.lock")).unwrap(), original_lock);
    snapshot::restore(&dir, None).unwrap();
    assert!(!dir.join("Cargo.lock").exists());

    let count = snapshot::list(&dir).len();
    fs::remove_dir_all(dir.join("app")).unwrap();
    snapshot::restore(&dir, Some(&snap.id)).unwrap();
    assert!(dir.join("app/src/main.rs").is_file());
    assert_eq!(snapshot::list(&dir).len(), count);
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
    assert_eq!(apply_json["ok"], true);
    assert!(matches!(apply_json["state"]["check"]["exit_code"].as_i64(), Some(0 | 2)), "{apply_body}");

    fs::remove_file(dir.join(".claude/settings.json")).expect("settings.json 삭제");
    let (st_claude, claude_body) = send_http(
        &server,
        "POST",
        "/api/harness/setup",
        Some(r#"{"id":"claude"}"#),
    );
    assert_eq!(st_claude, 200);
    let claude_json: Value = serde_json::from_str(&claude_body).expect("claude JSON");
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(claude_json["ok"], true);
    assert!(matches!(claude_json["state"]["check"]["exit_code"].as_i64(), Some(0 | 2)), "{claude_body}");
}

#[test]
fn 동시에_저장한_카드의_각_내용이_기록된다() {
    let dir = make_temp_dir("parallel_saves");
    let server = TestServer::new(&dir);
    let card_path = Path::new("blocks/greet/CARD.md");
    write_workspace(&dir, "[workspace]");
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
    let without_unit = watch();
    assert_ne!(without_unit, touched);
    fs::create_dir(dir.join("blocks/empty")).unwrap();
    let empty_unit = watch();
    assert_ne!(empty_unit, without_unit);
    #[cfg(unix)] {
        std::os::unix::fs::symlink("missing", dir.join("blocks/empty/CARD.md")).unwrap();
        assert_ne!(watch(), empty_unit);
    }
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

fn run_test_app(tag: &str, source: &str, stdin: &str) -> project::RunResult {
    let dir = make_temp_dir(tag);
    fs::create_dir(dir.join("src")).unwrap();
    fs::write(dir.join("Cargo.toml"), "[package]\nname='app'\nversion='0.1.0'\nedition='2024'\n").unwrap();
    fs::write(dir.join("src/main.rs"), source).unwrap();
    let result = project::run_app(&dir, &[], stdin);
    fs::remove_dir_all(dir).unwrap();
    result
}

#[test]
fn 앱이_큰_출력을_먼저_쓰고_표준입력을_읽어도_끝까지_실행된다() {
    let source = r#"
        use std::io::{self, Read, Write};
        fn main() {
            io::stdout().write_all(&vec![b'o'; 262144]).unwrap();
            io::stderr().write_all(&vec![b'e'; 262144]).unwrap();
            let mut input = String::new();
            io::stdin().read_to_string(&mut input).unwrap();
            print!("{}", input.len());
        }
    "#;
    let result = run_test_app("run_pipes", source, &"i".repeat(262144));
    assert!(!result.timed_out);
    assert_eq!(result.exit_code, 0);
    assert_eq!(result.stdout, format!("{}262144", "o".repeat(262144)));
    assert_eq!(result.stderr, "e".repeat(262144));
}

#[test]
fn 실행_출력을_각각_한도까지만_담고_남은_출력도_끝까지_읽는다() {
    let source = r#"
        use std::io::{self, Write};
        fn main() {
            io::stdout().write_all(&vec![b'o'; 3 * 1024 * 1024]).unwrap();
            io::stderr().write_all(&vec![b'e'; 3 * 1024 * 1024]).unwrap();
        }
    "#;
    let result = run_test_app("run_output_limit", source, "");
    assert_eq!(result.exit_code, 0);
    assert!(!result.timed_out);
    for (output, byte) in [(result.stdout, "o"), (result.stderr, "e")] {
        let (capture, suffix) = output.split_once('\n').expect("출력 생략 안내");
        assert_eq!(capture, byte.repeat(1024 * 1024));
        assert_eq!(suffix, "...(출력이 1MB를 넘어 잘렸습니다)");
    }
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
    write_workspace(&dir, "원본");
    let saved = snapshot::create(&dir, "valid").unwrap();
    let base = dir.join(".blockkit-snapshots");
    for (id, meta) in [
        ("missing", None),
        ("broken", Some("{")),
        ("no_label", Some(r#"{"id":"no_label","created_at_ms":5}"#)),
        ("mismatch", Some(r#"{"id":"wrong","created_at_ms":5,"label":"valid"}"#)),
    ] {
        let path = base.join(id);
        write_workspace(&path, "원본");
        if let Some(meta) = meta {
            fs::write(path.join("meta.json"), meta).unwrap();
        }
    }
    let listed = snapshot::list(&dir);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, saved.id);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 스냅샷에_앱이나_워크스페이스_설정이_없으면_목록과_복원에서_제외한다() {
    let dir = clone_blockkit_project("snapshot_incomplete");
    let base = dir.join(".blockkit-snapshots");
    let manifest = fs::read(dir.join("Cargo.toml")).unwrap();
    let app = fs::read(dir.join("app/src/main.rs")).unwrap();
    for name in ["app", "Cargo.toml"] {
        let snap = snapshot::create(&dir, "saved").unwrap();
        let item = base.join(&snap.id).join(name);
        if name == "app" {
            fs::remove_dir_all(&item).unwrap();
        } else {
            fs::remove_file(&item).unwrap();
        }
        assert!(snapshot::list(&dir).is_empty(), "{name}");
        assert!(snapshot::restore(&dir, Some(&snap.id)).is_err());
        if name == "app" {
            fs::write(&item, "폴더 자리에 파일").unwrap();
        } else {
            fs::create_dir(&item).unwrap();
        }
        assert!(snapshot::list(&dir).is_empty(), "{name}");
        assert!(snapshot::restore(&dir, Some(&snap.id)).is_err());
        assert_eq!(fs::read(dir.join("Cargo.toml")).unwrap(), manifest);
        assert_eq!(fs::read(dir.join("app/src/main.rs")).unwrap(), app);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 스냅샷_보관_한도에서_가장_오래된_기록을_복원하고_다시_되돌린다() {
    let dir = make_temp_dir("snapshot_retention");
    write_workspace(&dir, "설정");
    for version in 0..20 {
        fs::write(dir.join("app/value"), version.to_string()).unwrap();
        snapshot::create(&dir, "save").unwrap();
    }
    let oldest = snapshot::list(&dir).last().unwrap().id.clone();
    fs::write(dir.join("app/value"), "복원 직전").unwrap();
    assert_eq!(snapshot::restore(&dir, Some(&oldest)).unwrap().id, oldest);
    assert_eq!(fs::read_to_string(dir.join("app/value")).unwrap(), "0");
    let history = snapshot::list(&dir);
    assert_eq!(history.len(), 20);
    assert_eq!(history[0].label, "before_undo");
    snapshot::restore(&dir, None).unwrap();
    assert_eq!(fs::read_to_string(dir.join("app/value")).unwrap(), "복원 직전");
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn 링크로_연결한_스냅샷_루트와_개별_기록을_거부한다() {
    use std::os::unix::fs::symlink;

    let dir = make_temp_dir("snapshot_link");
    let outside = dir.join("external");
    let external_snap = outside.join("linked");
    write_workspace(&external_snap, "설정");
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
    write_workspace(&base.join("linked"), "설정");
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

#[test]
fn 기본_점검은_온라인_전체_점검으로_돌고_요청시에만_오프라인으로_돈다() {
    let dir = make_temp_dir("check_offline_flag");
    fs::write(dir.join("check"), "printf 'args:%s\\n' \"$*\" >> args.log\necho '결과: 전부 통과'\n").unwrap();
    write_workspace(&dir, "[workspace]");
    let server = TestServer::new(&dir);

    let (status, _) = send_http(&server, "GET", "/api/state", None);
    assert_eq!(status, 200);
    let (status, _) = send_http(&server, "POST", "/api/check", Some("{}"));
    assert_eq!(status, 200);
    let (status, _) = send_http(&server, "POST", "/api/check", Some(r#"{"offline":true}"#));
    assert_eq!(status, 200);

    let log = fs::read_to_string(dir.join("args.log")).unwrap();
    assert_eq!(log, "args:\nargs:\nargs:--offline\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 같은_부모_폴더의_프로젝트를_발견하고_안전하게_전환한다() {
    let parent = make_temp_dir("project_switch");
    let setup_project = |name: &str| {
        let dir = parent.join(name);
        fs::create_dir_all(dir.join("tools/check")).unwrap();
        fs::create_dir_all(dir.join("app")).unwrap();
        fs::write(dir.join("Cargo.toml"), "[workspace]\n").unwrap();
        fs::write(dir.join("check"), "echo '결과: 전부 통과'\n").unwrap();
        dir
    };
    let alpha = setup_project("alpha");
    let beta = setup_project("beta");
    let invalid = parent.join("not_blockkit");
    fs::create_dir_all(&invalid).unwrap();

    let server = TestServer::new(&alpha);

    let (status, body) = send_http(&server, "GET", "/api/state", None);
    assert_eq!(status, 200, "{body}");
    let state: Value = serde_json::from_str(&body).unwrap();
    let names: Vec<&str> = state["state"]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["name"].as_str())
        .collect();
    assert!(names.contains(&"alpha"), "{names:?}");
    assert!(names.contains(&"beta"), "{names:?}");
    assert!(!names.contains(&"not_blockkit"), "{names:?}");

    let payload = json!({ "path": beta.to_string_lossy() }).to_string();
    let (status, body) = send_http(&server, "POST", "/api/project/switch", Some(&payload));
    assert_eq!(status, 200, "{body}");
    let switched: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(switched["state"]["project_name"], "beta");
    let beta_canon = fs::canonicalize(&beta).unwrap();
    assert_eq!(switched["state"]["project_root"], beta_canon.to_string_lossy().as_ref());

    let (status, state_body) = send_http(&server, "GET", "/api/state", None);
    assert_eq!(status, 200, "{state_body}");
    let after: Value = serde_json::from_str(&state_body).unwrap();
    assert_eq!(after["state"]["project_name"], "beta");

    let (status, watch_body) = send_http(&server, "GET", "/api/watch", None);
    assert_eq!(status, 200, "{watch_body}");
    let watch: Value = serde_json::from_str(&watch_body).unwrap();
    assert_eq!(watch["project_root"], beta_canon.to_string_lossy().as_ref());

    let bad_payload = json!({ "path": invalid.to_string_lossy() }).to_string();
    let (status, _) = send_http(&server, "POST", "/api/project/switch", Some(&bad_payload));
    assert_eq!(status, 400);

    let (status, check_body) = send_http(&server, "GET", "/api/state", None);
    assert_eq!(status, 200, "{check_body}");
    let still_beta: Value = serde_json::from_str(&check_body).unwrap();
    assert_eq!(still_beta["state"]["project_name"], "beta");

    fs::remove_dir_all(parent).unwrap();
}

#[test]
fn 다른_프로젝트로_바뀐_뒤_이전_프로젝트_기준_수정_요청은_409로_막는다() {
    let parent = make_temp_dir("tab_conflict");
    let setup = |name: &str| {
        let dir = parent.join(name);
        fs::create_dir_all(dir.join("tools/check")).unwrap();
        fs::create_dir_all(dir.join("app")).unwrap();
        fs::create_dir_all(dir.join("blocks/greet")).unwrap();
        fs::write(dir.join("Cargo.toml"), "[workspace]\n").unwrap();
        fs::write(dir.join("check"), "echo '결과: 전부 통과'\n").unwrap();
        fs::write(dir.join("blocks/greet/CARD.md"), format!("## 하는 일\n\n{name}\n")).unwrap();
        dir
    };
    let alpha = setup("alpha");
    let beta = setup("beta");
    let alpha_canon = fs::canonicalize(&alpha).unwrap();
    let beta_canon = fs::canonicalize(&beta).unwrap();
    let server = TestServer::new(&alpha);

    let switch = json!({ "path": beta.to_string_lossy() }).to_string();
    assert_eq!(send_http(&server, "POST", "/api/project/switch", Some(&switch)).0, 200);

    let stale_save = json!({
        "project_root": alpha_canon.to_string_lossy(),
        "unit_rel": "blocks/greet",
        "raw_card": "## 하는 일\n\nstale_overwrite\n"
    }).to_string();
    let (status, err_body) = send_http(&server, "POST", "/api/card/save", Some(&stale_save));
    assert_eq!(status, 409, "{err_body}");
    assert!(fs::read_to_string(beta.join("blocks/greet/CARD.md")).unwrap().contains("beta"));

    let valid_save = json!({
        "project_root": beta_canon.to_string_lossy(),
        "unit_rel": "blocks/greet",
        "raw_card": "## 하는 일\n\nbeta_updated\n"
    }).to_string();
    assert_eq!(send_http(&server, "POST", "/api/card/save", Some(&valid_save)).0, 200);
    assert!(fs::read_to_string(beta.join("blocks/greet/CARD.md")).unwrap().contains("beta_updated"));

    fs::remove_dir_all(parent).unwrap();
}

#[test]
fn 직접_연_프로젝트_경로는_레지스트리에_저장되어_재시작_후에도_목록에_남는다() {
    let parent = make_temp_dir("registry_persist");
    let setup = |dir: &Path| {
        fs::create_dir_all(dir.join("tools/check")).unwrap();
        fs::create_dir_all(dir.join("app")).unwrap();
        fs::write(dir.join("Cargo.toml"), "[workspace]\n").unwrap();
        fs::write(dir.join("check"), "echo '결과: 전부 통과'\n").unwrap();
    };
    let first = parent.join("group_a/app_one");
    let second = parent.join("group_b/app_two");
    setup(&first);
    setup(&second);
    let registry = parent.join("config/projects.json");

    let server1 = TestServer::with_context(&first, http::AppContext::with_registry(Some(registry.clone())));
    let switch = json!({ "path": second.to_string_lossy() }).to_string();
    assert_eq!(send_http(&server1, "POST", "/api/project/switch", Some(&switch)).0, 200);
    assert!(registry.is_file());

    let server2 = TestServer::with_context(&first, http::AppContext::with_registry(Some(registry)));
    let (status, body) = send_http(&server2, "GET", "/api/state", None);
    assert_eq!(status, 200, "{body}");
    let state: Value = serde_json::from_str(&body).unwrap();
    let names: Vec<&str> = state["state"]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["name"].as_str())
        .collect();
    assert!(names.contains(&"app_one"), "{names:?}");
    assert!(names.contains(&"app_two"), "{names:?}");

    fs::remove_dir_all(parent).unwrap();
}

#[test]
fn 앱_프레임_파일을_읽고_새_흐름을_저장하며_허용_밖_경로는_거부한다() {
    let dir = make_temp_dir("frame_edit");
    write_workspace(&dir, "[workspace]");
    fs::create_dir_all(dir.join("app/src")).unwrap();
    fs::write(dir.join("app/src/main.rs"), "fn main() {}\n").unwrap();
    fs::write(dir.join("check"), "echo '결과: 전부 통과'\n").unwrap();
    let server = TestServer::new(&dir);

    let (status, body) = send_http(&server, "POST", "/api/frame/read", Some(r#"{"rel":"app/src/main.rs"}"#));
    assert_eq!(status, 200, "{body}");
    let read_json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(read_json["content"], "fn main() {}\n");

    let save_flow = r#"{"rel":"app/src/flows/billing.rs","content":"pub fn run() {}\n","create_only":true}"#;
    let (status, body) = send_http(&server, "POST", "/api/frame/save", Some(save_flow));
    assert_eq!(status, 200, "{body}");
    let save_json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(save_json["state"]["snapshots"][0]["label"], "frame_save");
    assert_eq!(fs::read_to_string(dir.join("app/src/flows/billing.rs")).unwrap(), "pub fn run() {}\n");

    let dup_flow = r#"{"rel":"app/src/flows/billing.rs","content":"overwrite\n","create_only":true}"#;
    assert_eq!(send_http(&server, "POST", "/api/frame/save", Some(dup_flow)).0, 400);
    assert_eq!(fs::read_to_string(dir.join("app/src/flows/billing.rs")).unwrap(), "pub fn run() {}\n");
    assert_eq!(send_http(&server, "POST", "/api/frame/save", Some(r#"{"rel":"app/src/main.rs"}"#)).0, 400);

    for bad_rel in ["tools/check/src/main.rs", "../escape.rs", "app/src/flows/fn.rs", "app/src/flows/std.rs", "blocks/greet/src/lib.rs"] {
        let payload = json!({ "rel": bad_rel, "content": "bad" }).to_string();
        assert_eq!(send_http(&server, "POST", "/api/frame/save", Some(&payload)).0, 400, "{bad_rel}");
        assert_eq!(send_http(&server, "POST", "/api/frame/read", Some(&payload)).0, 400, "{bad_rel}");
    }

    fs::remove_dir_all(dir).unwrap();
}

fn make_switch_target(parent: &Path) -> PathBuf {
    let target = parent.join("target_project");
    fs::create_dir_all(target.join("tools/check")).unwrap();
    fs::create_dir_all(target.join("app")).unwrap();
    fs::write(target.join("Cargo.toml"), "[workspace]\n").unwrap();
    fs::write(target.join("check"), "touch check_ran\necho '결과: 전부 통과'\n").unwrap();
    target
}

fn send_with_token_header(server: &TestServer, method: &str, path: &str, token_header: &str, body: &str) -> u16 {
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {}\r\nOrigin: http://{}\r\n{token_header}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        server.addr,
        server.addr,
        body.len()
    );
    parse_response(&server.exchange(&req)).0
}

#[test]
fn 토큰이_없거나_틀린_프로젝트_전환은_거부하고_점검을_실행하지_않는다() {
    let parent = make_temp_dir("token_switch");
    let home = parent.join("home_project");
    fs::create_dir_all(&home).unwrap();
    let target = make_switch_target(&parent);
    let server = TestServer::new(&home);
    let switch = json!({ "path": target.to_string_lossy() }).to_string();
    let wrong = "X-Studio-Token: 0000000000000000000000000000000000000000000000000000000000000000\r\n";
    let raw_no_origin = format!(
        "POST /api/project/switch HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{switch}",
        server.addr,
        switch.len()
    );

    assert_eq!(parse_response(&server.exchange(&raw_no_origin)).0, 403);
    assert_eq!(send_with_token_header(&server, "POST", "/api/project/switch", "", &switch), 403);
    assert_eq!(send_with_token_header(&server, "POST", "/api/project/switch", wrong, &switch), 403);
    assert!(!target.join("check_ran").exists());

    let right = format!("X-Studio-Token: {}\r\n", server.context.token());
    assert_eq!(send_with_token_header(&server, "POST", "/api/project/switch", &right, &switch), 200);
    assert!(target.join("check_ran").exists());
    fs::remove_dir_all(parent).unwrap();
}

#[test]
fn 토큰이_없거나_틀린_상태_조회는_거부한다() {
    let dir = make_temp_dir("token_state");
    fs::write(dir.join("check"), "touch check_ran\necho '결과: 전부 통과'\n").unwrap();
    let server = TestServer::new(&dir);
    let wrong = format!("X-Studio-Token: {}x\r\n", server.context.token());
    assert_eq!(send_with_token_header(&server, "GET", "/api/state", "", ""), 403);
    assert_eq!(send_with_token_header(&server, "GET", "/api/state", &wrong, ""), 403);
    assert!(!dir.join("check_ran").exists());
    let right = format!("X-Studio-Token: {}\r\n", server.context.token());
    assert_eq!(send_with_token_header(&server, "GET", "/api/state", &right, ""), 200);
    assert!(dir.join("check_ran").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 토큰을_건네는_파일은_토큰이_맞는_첫_요청_뒤에_지워진다() {
    let dir = make_temp_dir("token_handoff");
    let server = TestServer::new(&dir);
    let page = server.context.handoff_page("http://127.0.0.1:4173/#token=x").unwrap();
    assert_eq!(send_with_token_header(&server, "GET", "/api/watch", "", ""), 403);
    assert_eq!(send_with_token_header(&server, "GET", "/", "", ""), 200);
    assert!(page.is_file());
    let right = format!("X-Studio-Token: {}\r\n", server.context.token());
    assert_eq!(send_with_token_header(&server, "GET", "/api/watch", &right, ""), 200);
    assert!(!page.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 실행마다_다른_토큰을_만들고_화면_파일에는_토큰을_넣지_않는다() {
    let a = http::AppContext::default();
    let b = http::AppContext::default();
    assert_eq!(a.token().len(), 64);
    assert!(a.token().bytes().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a.token(), b.token());
    let dir = make_temp_dir("token_page");
    let server = TestServer::new(&dir);
    let raw = server.exchange(&format!("GET / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", server.addr));
    assert!(raw.starts_with("HTTP/1.1 200"));
    assert!(!raw.contains(server.context.token()));
    let script = server.exchange(&format!("GET /studio.js HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", server.addr));
    assert!(script.starts_with("HTTP/1.1 200"));
    assert!(!script.contains(server.context.token()));
    for response in [&raw, &script] {
        let head = response.split_once("\r\n\r\n").expect("HTTP 헤더 구분").0;
        let csp = head.lines().find(|h| h.starts_with("Content-Security-Policy:")).expect("CSP 헤더");
        assert!(csp.contains("default-src 'self'; script-src 'self'; style-src"));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 외부_출처의_get_요청은_403으로_막는다() {
    let dir = make_temp_dir("get_origin");
    let server = TestServer::new(&dir);
    for header in [
        "Origin: https://evil.example\r\n",
        "Referer: https://evil.example/page\r\n",
    ] {
        for path in ["/api/state", "/studio.js"] {
            let req = format!(
                "GET {path} HTTP/1.1\r\nHost: {}\r\nX-Studio-Token: {}\r\n{header}\r\n",
                server.addr,
                server.context.token()
            );
            assert_eq!(parse_response(&server.exchange(&req)).0, 403);
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn 엘리베이터는_독립_세로_레인에서_숨은_층을_고르지_않고_끊김_없이_움직인다() {
    let dir = make_temp_dir("elevator");
    let server = TestServer::new(&dir);
    let (status, served) = send_http(&server, "GET", "/", None);
    assert_eq!(status, 200);
    for html in [studio::ui::HTML, served.as_str()] {
        assert!(html.contains(".elevator-shaft{display:grid;grid-template-columns:54px minmax(0,1fr)"));
        assert!(html.contains(".shaft-controls{display:flex;flex-direction:column"));
        assert!(html.contains("<script src=\"/studio.js\"></script>"));
        assert!(!html.contains("<script>"));
    }
    let raw = server.exchange(&format!("GET /studio.js HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", server.addr));
    let head = raw.split_once("\r\n\r\n").expect("HTTP 헤더 구분").0;
    assert!(head.lines().any(|h| h.eq_ignore_ascii_case("Content-Type: application/javascript; charset=utf-8")));
    let (status, served_js) = parse_response(&raw);
    assert_eq!(status, 200);
    for html in [studio::ui::JS, served_js.as_str()] {
        let track = html.find("<section class=\"elevator-shaft\"><div class=\"elevator-track\"").expect("샤프트 첫 칸은 트랙");
        let controls = html.find("<div class=\"shaft-controls\">").expect("흐름 컨트롤 칸");
        assert!(track < controls);
        assert!(html.contains("function resolveElevatorTarget()"));
        assert!(html.contains("'.floor-rooms:not([hidden]) .room.selected:not(.frame-card)'"));
        assert!(!html.contains("archContent.querySelector('.room.selected')"));
        assert!(html.contains("new ResizeObserver(() => drawArchitectureEdges(false))"));
        assert!(html.contains("window.addEventListener('resize', () => drawArchitectureEdges(false))"));
        assert!(!html.contains("new ResizeObserver(drawArchitectureEdges)"));
        assert!(html.contains("drawArchitectureEdges(true);"));
        assert!(html.contains("resetElevatorState();"));
        assert!(html.contains("elevatorState.selectedFrame === 'app'"));
        assert!(html.contains("elevatorState.flowStopIndex = activeMapId === flow.id ? elevatorState.flowStopIndex + 1 : 0;"));
        assert!(html.contains("elevatorState.raf1 = requestAnimationFrame(()=>{\n    elevatorState.raf1 = 0;\n    elevatorState.raf2 = requestAnimationFrame("));
        assert!(html.contains("if(Math.abs(targetY - (elevatorState.targetY ?? targetY)) <= 2) return;"));
    }
    fs::remove_dir_all(dir).unwrap();
}
