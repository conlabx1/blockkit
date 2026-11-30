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
      "Edit(/tools/check/**)",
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

fn normalize_json(raw: &str) -> Option<Value> {
    serde_json::from_str::<Value>(raw).ok()
}

pub fn status(root: &Path) -> Value {
    let items: Vec<Value> = SPECS
        .iter()
        .map(|spec| {
            let st = if !spec.can_apply {
                "manual"
            } else {
                let path = root.join(spec.file);
                match fs::read_to_string(&path) {
                    Ok(actual) => {
                        let same = match (normalize_json(&actual), normalize_json(spec.expected)) {
                            (Some(a), Some(b)) => a == b,
                            _ => actual.trim() == spec.expected.trim(),
                        };
                        if same { "ready" } else { "modified" }
                    }
                    Err(_) => "missing",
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

pub fn apply(root: &Path, id: &str) -> Result<String, String> {
    let spec = SPECS
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("알 수 없는 하네스입니다: {id}"))?;
    if !spec.can_apply {
        return Err("Hermes 설정은 내 홈 폴더(~/.hermes/config.yaml)에 직접 복사해 붙여 넣어야 합니다.".to_string());
    }
    crate::project::ensure_no_symlink_along(root, Path::new(spec.file))?;
    let target = root.join(spec.file);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("설정 폴더 생성 실패: {e}"))?;
    }
    crate::project::atomic_write(&target, &format!("{}\n", spec.expected))
        .map_err(|e| format!("설정 파일 저장 실패: {e}"))?;
    Ok(spec.name.to_string())
}
