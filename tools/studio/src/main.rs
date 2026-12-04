use studio::http;

use std::env;
use std::io;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

const MAX_CONNECTIONS: usize = 32;

struct ConnectionGuard(Arc<AtomicUsize>);

impl ConnectionGuard {
    fn acquire(active: &Arc<AtomicUsize>) -> Option<Self> {
        active.try_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
            (count < MAX_CONNECTIONS).then_some(count + 1)
        }).ok()?;
        Some(Self(Arc::clone(active)))
    }
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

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

fn default_registry_path() -> Option<PathBuf> {
    if let Some(path) = env::var_os("BLOCKKIT_STUDIO_REGISTRY") {
        return Some(PathBuf::from(path));
    }
    #[cfg(windows)]
    {
        env::var_os("APPDATA")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(|base| PathBuf::from(base).join("blockkit-studio").join("projects.json"))
    }
    #[cfg(not(windows))]
    {
        env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join(".config")
                .join("blockkit-studio")
                .join("projects.json")
        })
    }
}

fn browser_command(context: &http::AppContext, url: &str) -> io::Result<Command> {
    let page = context.handoff_page(url)?;
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(windows)]
    let mut command = Command::new("cmd");
    #[cfg(windows)]
    command.args(["/C", "start", ""]);
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = Command::new("xdg-open");
    command.arg(page);
    Ok(command)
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

    if !root.join("check").is_file() && !root.join("check.cmd").is_file() {
        eprintln!("blockkit 프로젝트 폴더가 아닙니다: {}", root.display());
        return ExitCode::FAILURE;
    }

    if let Err(err) = http::startup_recovery(&root) {
        eprintln!("프로젝트를 열지 못했습니다: {err}");
        return ExitCode::FAILURE;
    }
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

    let context = Arc::new(http::AppContext::with_registry(default_registry_path()));
    let url = format!("http://127.0.0.1:{actual_port}/#token={}", context.token());
    println!("Blockkit 공방이 열렸습니다: {url}");

    if !no_open {
        match browser_command(&context, &url) {
            Ok(mut command) => {
                let _ = command.spawn();
            }
            Err(err) => eprintln!("브라우저를 열지 못했습니다: {err}"),
        }
    }

    let shared_root = Arc::new(root);
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        let Some(guard) = ConnectionGuard::acquire(&active) else {
            http::reject_busy(stream);
            continue;
        };
        let root_ref = Arc::clone(&shared_root);
        let context = Arc::clone(&context);
        if let Err(err) = thread::Builder::new().spawn(move || {
            let _guard = guard;
            http::handle_connection(stream, &root_ref, &context);
        }) {
            eprintln!("연결 처리 스레드 생성 실패: {err}");
        }
    }

    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 연결이_끝나면_한_자리가_다시_열린다() {
        let active = Arc::new(AtomicUsize::new(0));
        let mut guards: Vec<_> = (0..MAX_CONNECTIONS)
            .map(|_| ConnectionGuard::acquire(&active).unwrap())
            .collect();
        assert!(ConnectionGuard::acquire(&active).is_none());
        guards.pop();
        assert!(ConnectionGuard::acquire(&active).is_some());
    }

    #[test]
    fn 브라우저를_여는_명령의_인자에는_토큰이_없고_건네는_파일은_주인만_읽는다() {
        let context = http::AppContext::default();
        let url = format!("http://127.0.0.1:4173/#token={}", context.token());
        let command = browser_command(&context, &url).unwrap();
        let args: Vec<String> = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert!(args.iter().all(|arg| !arg.contains(context.token())), "{args:?}");
        let page = PathBuf::from(args.last().unwrap());
        assert!(std::fs::read_to_string(&page).unwrap().contains(&url));
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::MetadataExt::mode(&std::fs::metadata(&page).unwrap()) & 0o777, 0o600);
        std::fs::remove_file(page).unwrap();
    }
}
