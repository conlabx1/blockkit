use crate::{project, snapshot};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const ANTIGRAVITY_HOOKS: &str = r#"{
  "blockkit": {
    "Stop": [
      {
        "type": "command",
        "command": "sh -c 'd=$(pwd); while [ ! -f \"$d/check\" ] || [ ! -d \"$d/tools/check\" ]; do [ \"$d\" = / ] && exit 0; d=$(dirname \"$d\"); done; exec sh \"$d/check\" --hook antigravity'",
        "timeout": 300
      }
    ],
    "PreToolUse": [
      {
        "matcher": ".*",
        "hooks": [
          {
            "type": "command",
            "command": "sh -c 'd=$(pwd); while [ ! -f \"$d/check\" ] || [ ! -d \"$d/tools/check\" ]; do [ \"$d\" = / ] && exit 0; d=$(dirname \"$d\"); done; exec sh \"$d/check\" --guard antigravity'",
            "timeout": 60
          }
        ]
      }
    ]
  }
}"#;

const CLAUDE_SETTINGS: &str = r#"{
  "permissions": {
    "deny": [
      "Edit(/check)",
      "Edit(/check.cmd)",
      "Edit(/studio)",
      "Edit(/studio.cmd)",
      "Edit(/tools/check/**)",
      "Edit(/tools/studio/**)",
      "Edit(/.claude/settings.json)",
      "Edit(/rust-toolchain.toml)",
      "Edit(/rust-toolchain)",
      "Edit(/.cargo/**)",
      "Edit(/.codex/**)",
      "Edit(/.agents/hooks.json)"
    ],
    "ask": [
      "Edit(/Cargo.toml)",
      "Edit(/Cargo.lock)",
      "Edit(/AGENTS.md)",
      "Edit(/CLAUDE.md)",
      "Edit(/.claude/**)",
      "Edit(/blocks/**/CARD.md)",
      "Edit(/doors/**/CARD.md)",
      "Bash(rm *)",
      "Bash(mv *)",
      "Bash(cp *)"
    ]
  },
  "hooks": {
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "sh \"${CLAUDE_PROJECT_DIR}/check\" --hook",
            "timeout": 300
          }
        ]
      }
    ]
  }
}"#;

const CODEX_HOOKS: &str = r#"{
  "hooks": {
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "sh -c 'd=$(pwd); while [ ! -f \"$d/check\" ] || [ ! -d \"$d/tools/check\" ]; do [ \"$d\" = / ] && exit 0; d=$(dirname \"$d\"); done; exec sh \"$d/check\" --hook codex'",
            "timeout": 300
          }
        ]
      }
    ],
    "PreToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "sh -c 'd=$(pwd); while [ ! -f \"$d/check\" ] || [ ! -d \"$d/tools/check\" ]; do [ \"$d\" = / ] && exit 0; d=$(dirname \"$d\"); done; exec sh \"$d/check\" --guard codex'",
            "timeout": 60
          }
        ]
      }
    ]
  }
}"#;

const HERMES_YAML: &str = r#"hooks:
  pre_verify:
    - command: "sh -c 'd=$(pwd); while [ ! -f \"$d/check\" ] || [ ! -d \"$d/tools/check\" ]; do [ \"$d\" = / ] && exit 0; d=$(dirname \"$d\"); done; exec sh \"$d/check\" --hook hermes'"
      timeout: 300
  pre_tool_call:
    - command: "sh -c 'd=$(pwd); while [ ! -f \"$d/check\" ] || [ ! -d \"$d/tools/check\" ]; do [ \"$d\" = / ] && exit 0; d=$(dirname \"$d\"); done; exec sh \"$d/check\" --guard hermes'"
      timeout: 60
      fail_closed: true"#;

struct HarnessSpec {
    id: &'static str,
    name: &'static str,
    file: &'static str,
    guide: &'static str,
    expected: &'static str,
    can_apply: bool,
}

const SPECS: &[HarnessSpec] = &[
    HarnessSpec {
        id: "antigravity",
        name: "Antigravity",
        file: ".agents/hooks.json",
        guide: "이 폴더를 Antigravity로 열면 자동으로 턴 끝 점검과 도구 지킴이가 동작합니다.",
        expected: ANTIGRAVITY_HOOKS,
        can_apply: true,
    },
    HarnessSpec {
        id: "claude",
        name: "Claude Code",
        file: ".claude/settings.json",
        guide: "프로젝트 맨 위에서 Claude Code를 열면 잠금·승인 규칙과 턴 끝 점검이 함께 동작합니다.",
        expected: CLAUDE_SETTINGS,
        can_apply: true,
    },
    HarnessSpec {
        id: "codex",
        name: "Codex",
        file: ".codex/hooks.json",
        guide: "Codex에서 프로젝트를 신뢰하고 /hooks 메뉴에서 두 훅을 허용하면 바로 동작합니다.",
        expected: CODEX_HOOKS,
        can_apply: true,
    },
    HarnessSpec {
        id: "hermes",
        name: "Hermes",
        file: "~/.hermes/config.yaml",
        guide: "프로젝트 밖 개인 설정 파일(~/.hermes/config.yaml)에 아래 내용을 붙여 넣어 사용합니다.",
        expected: HERMES_YAML,
        can_apply: false,
    },
];

pub fn status(root: &Path) -> Value {
    let items: Vec<Value> = SPECS
        .iter()
        .map(|spec| {
            let st = if !spec.can_apply {
                "manual"
            } else {
                let path = root.join(spec.file);
                match project::ensure_no_symlink_along(root, Path::new(spec.file))
                    .ok()
                    .filter(|_| path.is_file())
                    .and_then(|()| fs::read_to_string(&path).ok())
                {
                    Some(actual) => {
                        let same = match (
                            serde_json::from_str::<Value>(&actual),
                            serde_json::from_str::<Value>(spec.expected),
                        ) {
                            (Ok(a), Ok(b)) => a == b,
                            _ => actual.trim() == spec.expected.trim(),
                        };
                        if same { "ready" } else { "modified" }
                    }
                    None => "missing",
                }
            };
            json!({
                "id": spec.id,
                "name": spec.name,
                "file": spec.file,
                "status": st,
                "can_apply": spec.can_apply,
                "guide": spec.guide,
                "snippet": spec.expected,
            })
        })
        .collect();
    Value::Array(items)
}

fn prune_harness_backups(base: &Path, keep: &str) {
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    let mut dirs: Vec<(std::time::SystemTime, std::path::PathBuf)> = entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with("harness-")
                && name != keep
                && e.file_type().is_ok_and(|t| t.is_dir())
        })
        .map(|e| {
            let modified = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            (modified, e.path())
        })
        .collect();
    if dirs.len() < 20 {
        return;
    }
    dirs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    for (_, old) in &dirs[..dirs.len() - 19] {
        let _ = fs::remove_dir_all(old);
    }
}

pub fn apply(root: &Path, id: &str) -> Result<String, String> {
    let spec = SPECS
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("알 수 없는 하네스입니다: {id}"))?;
    if !spec.can_apply {
        return Err("Hermes 설정은 내 홈 폴더(~/.hermes/config.yaml)에 직접 복사해 붙여 넣어야 합니다.".to_string());
    }
    project::ensure_no_symlink_along(root, Path::new(spec.file))?;
    let target = root.join(spec.file);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("설정 폴더 생성 실패: {e}"))?;
    }
    let contents = format!("{}\n", spec.expected);
    match fs::symlink_metadata(&target) {
        Ok(meta) if meta.is_file() => {
            if meta.len() == contents.len() as u64
                && fs::read(&target).is_ok_and(|bytes| bytes == contents.as_bytes())
            {
                return Ok(spec.name.to_string());
            }
            let base = Path::new(snapshot::SNAPSHOT_DIR);
            project::ensure_no_symlink_along(root, base)?;
            let base = root.join(base);
            fs::create_dir_all(&base).map_err(|e| format!("설정 백업 폴더 생성 실패: {e}"))?;
            let id = snapshot::unique_dir(&base, &format!("harness-{}", spec.id))?;
            let backup = base.join(&id).join(spec.file);
            fs::create_dir_all(backup.parent().expect("하네스 설정 폴더"))
                .and_then(|()| fs::copy(&target, &backup))
                .and_then(|_| fs::File::options().write(true).open(&backup)?.sync_all())
                .map_err(|e| format!("기존 설정 백업 실패: {e}"))?;
            prune_harness_backups(&base, &id);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Ok(_) => return Err("설정 경로가 일반 파일이 아닙니다.".into()),
        Err(e) => return Err(format!("기존 설정 확인 실패: {e}")),
    }
    project::atomic_write(&target, &contents).map_err(|e| format!("설정 파일 저장 실패: {e}"))?;
    Ok(spec.name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 하네스_백업_정리는_방금_만든_폴더를_지우지_않고_20개만_유지한다() {
        let dir = std::env::temp_dir().join(format!("blockkit-harness-prune-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for i in 1..=22 {
            fs::create_dir(dir.join(format!("harness-claude-{i}"))).unwrap();
        }
        fs::create_dir(dir.join("harness-claude")).unwrap();
        prune_harness_backups(&dir, "harness-claude");
        assert!(dir.join("harness-claude").is_dir());
        let remaining = fs::read_dir(&dir).unwrap().count();
        assert_eq!(remaining, 20);
        let _ = fs::remove_dir_all(&dir);
    }
}
