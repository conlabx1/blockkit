use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SNAPSHOT_DIR: &str = ".blockkit-snapshots";
const MAX_SNAPSHOTS: usize = 20;

#[derive(Clone)]
pub struct SnapshotMeta {
    pub id: String,
    pub created_at_ms: u64,
    pub label: String,
}

fn sanitize_label(label: &str) -> String {
    let mut out = String::new();
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('_');
        }
        if out.len() >= 28 {
            break;
        }
    }
    if out.is_empty() {
        "save".to_string()
    } else {
        out
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.exists() {
        return Ok(());
    }
    fs::create_dir_all(dst).map_err(|e| format!("스냅샷 폴더 생성 실패: {e}"))?;
    let entries = fs::read_dir(src).map_err(|e| format!("폴더 읽기 실패: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("항목 읽기 실패: {e}"))?;
        let file_type = entry
            .file_type()
            .map_err(|e| format!("파일 종류 확인 실패: {e}"))?;
        if file_type.is_symlink() {
            continue;
        }
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if file_type.is_file() {
            fs::copy(&from, &to).map_err(|e| format!("파일 복사 실패: {e}"))?;
        }
    }
    Ok(())
}

fn snapshots_root(root: &Path) -> PathBuf {
    root.join(SNAPSHOT_DIR)
}

pub fn create(root: &Path, label: &str) -> Result<SnapshotMeta, String> {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0);
    let safe_label = sanitize_label(label);
    let base_dir = snapshots_root(root);
    fs::create_dir_all(&base_dir).map_err(|e| format!("스냅샷 루트 생성 실패: {e}"))?;

    let mut id = format!("{now_ms:016}-{safe_label}");
    let mut seq = 1usize;
    while base_dir.join(&id).exists() {
        id = format!("{now_ms:016}-{seq}-{safe_label}");
        seq += 1;
    }

    let snap_dir = base_dir.join(&id);
    fs::create_dir_all(&snap_dir).map_err(|e| format!("스냅샷 생성 실패: {e}"))?;

    for dir_name in ["blocks", "doors", "app"] {
        copy_dir_recursive(&root.join(dir_name), &snap_dir.join(dir_name))?;
    }
    for file_name in ["Cargo.toml", "Cargo.lock"] {
        let src = root.join(file_name);
        if src.is_file() {
            fs::copy(&src, snap_dir.join(file_name))
                .map_err(|e| format!("{file_name} 백업 실패: {e}"))?;
        }
    }

    let meta = SnapshotMeta {
        id: id.clone(),
        created_at_ms: now_ms,
        label: label.to_string(),
    };
    let meta_json = json!({
        "id": meta.id,
        "created_at_ms": meta.created_at_ms,
        "label": meta.label,
    });
    fs::write(snap_dir.join("meta.json"), meta_json.to_string())
        .map_err(|e| format!("스냅샷 메타 저장 실패: {e}"))?;

    prune_old(root);
    Ok(meta)
}

fn prune_old(root: &Path) {
    let all = list(root);
    if all.len() <= MAX_SNAPSHOTS {
        return;
    }
    let base_dir = snapshots_root(root);
    for old in all.into_iter().skip(MAX_SNAPSHOTS) {
        let _ = fs::remove_dir_all(base_dir.join(old.id));
    }
}

pub fn list(root: &Path) -> Vec<SnapshotMeta> {
    let base_dir = snapshots_root(root);
    let Ok(entries) = fs::read_dir(&base_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() {
            continue;
        }
        let id = match entry.file_name().into_string() {
            Ok(s) => s,
            Err(_) => continue,
        };
        let meta_path = entry.path().join("meta.json");
        let meta_raw = fs::read_to_string(&meta_path).unwrap_or_default();
        let parsed: Value = serde_json::from_str(&meta_raw).unwrap_or(Value::Null);
        let created_at_ms = parsed
            .get("created_at_ms")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let label = parsed
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or(&id)
            .to_string();
        items.push(SnapshotMeta {
            id,
            created_at_ms,
            label,
        });
    }
    items.sort_by(|a, b| b.id.cmp(&a.id));
    items
}

pub fn restore(root: &Path, id: Option<&str>) -> Result<SnapshotMeta, String> {
    let all = list(root);
    let target = match id {
        Some(wanted) if !wanted.trim().is_empty() => {
            if wanted.contains("..") || wanted.contains('/') || wanted.contains('\\') {
                return Err("잘못된 되돌리기 지점 이름입니다.".to_string());
            }
            all.into_iter()
                .find(|s| s.id == wanted)
                .ok_or_else(|| "해당 되돌리기 지점을 찾지 못했습니다.".to_string())?
        }
        _ => all
            .into_iter()
            .next()
            .ok_or_else(|| "되돌릴 이전 기록이 아직 없습니다.".to_string())?,
    };

    let snap_dir = snapshots_root(root).join(&target.id);
    if !snap_dir.is_dir() {
        return Err("되돌리기 폴더가 손상되었거나 없습니다.".to_string());
    }

    for dir_name in ["blocks", "doors", "app"] {
        let dst = root.join(dir_name);
        if dst.exists() {
            fs::remove_dir_all(&dst).map_err(|e| format!("{dir_name} 비우기 실패: {e}"))?;
        }
        let src = snap_dir.join(dir_name);
        if src.is_dir() {
            copy_dir_recursive(&src, &dst)?;
        }
    }

    for file_name in ["Cargo.toml", "Cargo.lock"] {
        let src = snap_dir.join(file_name);
        if src.is_file() {
            fs::copy(&src, root.join(file_name))
                .map_err(|e| format!("{file_name} 복원 실패: {e}"))?;
        }
    }

    Ok(target)
}

pub fn meta_to_json(meta: &SnapshotMeta) -> Value {
    json!({
        "id": meta.id,
        "created_at_ms": meta.created_at_ms,
        "label": meta.label,
    })
}
