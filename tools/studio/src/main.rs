use studio::{http, snapshot};

use std::env;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::{Arc, Mutex};
use std::thread;

fn parse_args() -> Result<(PathBuf, Option<u16>, bool), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root: Option<PathBuf> = None;
    let mut port: Option<u16> = None;
    let mut no_open = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| "--root 뒤에 폴더 경로가 필요합니다.".to_string())?;
                root = Some(PathBuf::from(val));
            }
            "--port" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| "--port 뒤에 포트 번호가 필요합니다.".to_string())?;
                let parsed: u16 = val
                    .parse()
                    .map_err(|_| format!("잘못된 포트 번호입니다: {val}"))?;
                port = Some(parsed);
            }
            "--no-open" => no_open = true,
            other => return Err(format!("알 수 없는 옵션입니다: {other}")),
        }
        i += 1;
    }

    let resolved_root = match root {
        Some(p) => p,
        None => env::current_dir().map_err(|e| format!("현재 폴더 확인 실패: {e}"))?,
    };
    Ok((resolved_root, port, no_open))
}

fn bind_listener(requested_port: Option<u16>) -> Result<TcpListener, String> {
    if let Some(p) = requested_port {
        return TcpListener::bind(("127.0.0.1", p))
            .map_err(|e| format!("포트 {p} 에서 서버를 열지 못했습니다: {e}"));
    }
    TcpListener::bind(("127.0.0.1", 4173))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
        .map_err(|e| format!("로컬 서버를 열지 못했습니다: {e}"))
}

fn main() -> ExitCode {
    let (root, requested_port, no_open) = match parse_args() {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };

    if !root.join("check").is_file() {
        eprintln!("blockkit 프로젝트 폴더가 아닙니다: {}", root.display());
        return ExitCode::FAILURE;
    }

    let _ = snapshot::recover_interrupted_restore(&root);
    let listener = match bind_listener(requested_port) {
        Ok(l) => l,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };

    let actual_port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(err) => {
            eprintln!("서버 주소를 확인하지 못했습니다: {err}");
            return ExitCode::FAILURE;
        }
    };

    let url = format!("http://127.0.0.1:{actual_port}");
    println!("Blockkit 공방이 열렸습니다: {url}");

    if !no_open {
        let _ = Command::new("open").arg(&url).spawn();
    }

    let shared_root = Arc::new(root);
    let write_lock = Arc::new(Mutex::new(()));
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        let root_ref = Arc::clone(&shared_root);
        let lock = Arc::clone(&write_lock);
        thread::spawn(move || {
            http::handle_connection(stream, &root_ref, lock);
        });
    }

    ExitCode::SUCCESS
}
