use crate::project::ensure_no_symlink_along;
use serde_json::{Value, json};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const SNAPSHOT_DIR: &str = ".blockkit-snapshots";
const MAX_SNAPSHOTS: usize = 20;
const DIRS: [&str; 3] = ["blocks", "doors", "app"];
const MANIFESTS: [&str; 2] = ["Cargo.toml", "Cargo.lock"];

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

fn metadata(path: &Path) -> Result<Option<fs::Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_symlink() => {
            Err(format!("링크 경로는 다룰 수 없습니다: {}", path.display()))
        }
        Ok(meta) => Ok(Some(meta)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("파일 정보 확인 실패: {err}")),
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir(dst).map_err(|e| format!("스냅샷 폴더 생성 실패: {e}"))?;
    let entries = fs::read_dir(src).map_err(|e| format!("폴더 읽기 실패: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("항목 읽기 실패: {e}"))?;
        let file_type = entry
            .file_type()
            .map_err(|e| format!("파일 종류 확인 실패: {e}"))?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if file_type.is_file() {
            fs::copy(&from, &to).map_err(|e| format!("파일 복사 실패: {e}"))?;
        } else {
            return Err(format!("백업할 수 없는 파일입니다: {}", from.display()));
        }
    }
    Ok(())
}

fn copy_item(src: &Path, dst: &Path, name: &str) -> Result<(), String> {
    let from = src.join(name);
    let Some(meta) = metadata(&from)? else {
        return Ok(());
    };
    let to = dst.join(name);
    if DIRS.contains(&name) && meta.is_dir() {
        copy_dir_recursive(&from, &to)
    } else if MANIFESTS.contains(&name) && meta.is_file() {
        fs::copy(from, to).map_err(|e| format!("{name} 복사 실패: {e}"))?;
        Ok(())
    } else {
        Err(format!("{name} 파일 종류가 올바르지 않습니다."))
    }
}

fn unique_dir(parent: &Path, stem: &str) -> Result<String, String> {
    let mut id = stem.to_string();
    let mut sequence = 0;
    loop {
        match fs::create_dir(parent.join(&id)) {
            Ok(()) => return Ok(id),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {
                ensure_no_symlink_along(parent, Path::new(&id))?;
                sequence += 1;
                id = format!("{stem}-{sequence}");
            }
            Err(err) => return Err(format!("스냅샷 폴더 생성 실패: {err}")),
        }
    }
}

pub fn create(root: &Path, label: &str) -> Result<SnapshotMeta, String> {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0);
    let base_dir = root.join(SNAPSHOT_DIR);
    ensure_no_symlink_along(root, Path::new(SNAPSHOT_DIR))?;
    fs::create_dir_all(&base_dir).map_err(|e| format!("스냅샷 루트 생성 실패: {e}"))?;
    let id = unique_dir(&base_dir, &format!("{now_ms:016}-{}", sanitize_label(label)))?;
    let snap_dir = base_dir.join(&id);

    let meta = SnapshotMeta {
        id,
        created_at_ms: now_ms,
        label: label.to_string(),
    };
    let save = || {
        for name in DIRS.into_iter().chain(MANIFESTS) {
            copy_item(root, &snap_dir, name)?;
        }
        fs::write(snap_dir.join("meta.json"), meta_to_json(&meta).to_string())
            .map_err(|e| format!("스냅샷 메타 저장 실패: {e}"))
    };
    if let Err(err) = save() {
        if ensure_no_symlink_along(root, &Path::new(SNAPSHOT_DIR).join(&meta.id)).is_ok() {
            let _ = fs::remove_dir_all(snap_dir);
        }
        return Err(err);
    }
    prune_old(root);
    Ok(meta)
}

fn prune_old(root: &Path) {
    for old in list(root).into_iter().skip(MAX_SNAPSHOTS) {
        let rel = Path::new(SNAPSHOT_DIR).join(old.id);
        if ensure_no_symlink_along(root, &rel).is_ok() {
            let _ = fs::remove_dir_all(root.join(rel));
        }
    }
}

fn read_meta(root: &Path, id: String) -> Option<SnapshotMeta> {
    let rel = Path::new(SNAPSHOT_DIR).join(&id).join("meta.json");
    ensure_no_symlink_along(root, &rel).ok()?;
    let path = root.join(rel);
    if !fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    let parsed: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    if parsed.get("id")?.as_str()? != id {
        return None;
    }
    Some(SnapshotMeta {
        id,
        created_at_ms: parsed.get("created_at_ms")?.as_u64()?,
        label: parsed.get("label")?.as_str()?.to_string(),
    })
}

pub fn list(root: &Path) -> Vec<SnapshotMeta> {
    if ensure_no_symlink_along(root, Path::new(SNAPSHOT_DIR)).is_err() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(root.join(SNAPSHOT_DIR)) else {
        return Vec::new();
    };
    let mut items: Vec<_> = entries
        .flatten()
        .filter_map(|entry| read_meta(root, entry.file_name().into_string().ok()?))
        .collect();
    items.sort_by(|a, b| b.id.cmp(&a.id));
    items
}

fn rollback(root: &Path, backup: &Path, prepared: &[&str]) -> Result<(), String> {
    let mut failures = Vec::new();
    for name in prepared.iter().rev() {
        let dst = root.join(name);
        let undo = || {
            if let Some(meta) = metadata(&dst)? {
                if meta.is_dir() {
                    fs::remove_dir_all(&dst)
                } else {
                    fs::remove_file(&dst)
                }
                .map_err(|e| format!("{name} 정리 실패: {e}"))?;
            }
            let saved = backup.join(name);
            if metadata(&saved)?.is_some() {
                fs::rename(saved, dst).map_err(|e| format!("{name} 원본 복구 실패: {e}"))?;
            }
            Ok::<(), String>(())
        };
        if let Err(err) = undo() {
            failures.push(err);
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{}. 원본 보관 위치: {}",
            failures.join(", "),
            backup.display()
        ))
    }
}

pub fn restore(root: &Path, id: Option<&str>) -> Result<SnapshotMeta, String> {
    ensure_no_symlink_along(root, Path::new(SNAPSHOT_DIR))?;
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
    let base_dir = root.join(SNAPSHOT_DIR);
    ensure_no_symlink_along(&base_dir, Path::new(&target.id))?;
    let snap_dir = base_dir.join(&target.id);
    if !metadata(&snap_dir)?.is_some_and(|meta| meta.is_dir()) {
        return Err("되돌리기 폴더가 손상되었거나 없습니다.".to_string());
    }

    let mut names = DIRS.to_vec();
    for name in MANIFESTS {
        if metadata(&snap_dir.join(name))?.is_some() {
            names.push(name);
        }
    }
    let backup = base_dir.join(unique_dir(&base_dir, ".restore-backup")?);
    let mut prepared = Vec::new();
    let mut replace = || {
        for &name in &names {
            let dst = root.join(name);
            if metadata(&dst)?.is_some() {
                fs::rename(&dst, backup.join(name))
                    .map_err(|e| format!("{name} 원본 이동 실패: {e}"))?;
            }
            prepared.push(name);
        }
        for name in &names {
            copy_item(&snap_dir, root, name)?;
        }
        Ok::<(), String>(())
    };
    if let Err(err) = replace() {
        rollback(root, &backup, &prepared)
            .map_err(|rollback_err| format!("{err}. {rollback_err}"))?;
        fs::remove_dir(&backup).map_err(|e| format!("{err}. 빈 백업 폴더 정리 실패: {e}"))?;
        return Err(err);
    }
    fs::remove_dir_all(&backup)
        .map_err(|e| format!("복원 후 백업 정리 실패 ({}): {e}", backup.display()))?;
    Ok(target)
}

pub fn meta_to_json(meta: &SnapshotMeta) -> Value {
    json!({
        "id": meta.id,
        "created_at_ms": meta.created_at_ms,
        "label": meta.label,
    })
}
