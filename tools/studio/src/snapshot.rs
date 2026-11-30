use crate::project::ensure_no_symlink_along;
use serde_json::{Value, json};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const SNAPSHOT_DIR: &str = ".blockkit-snapshots";
const RESTORE_BACKUP: &str = ".restore-backup";
const RESTORE_FINISHED: &str = ".restore-finished";
const MAX_SNAPSHOTS: usize = 20;
const DIRS: [&str; 3] = ["blocks", "doors", "app"];
const MANIFESTS: [&str; 2] = ["Cargo.toml", "Cargo.lock"];

#[derive(Clone)]
pub struct SnapshotMeta {
    pub id: String,
    pub created_at_ms: u64,
    pub label: String,
    lockfile_absent: bool,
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

fn item_exists(dir: &Path, name: &str) -> Result<bool, String> {
    let path = dir.join(name);
    match metadata(&path)? {
        None => Ok(false),
        Some(meta) if DIRS.contains(&name) && meta.is_dir() => Ok(true),
        Some(meta) if MANIFESTS.contains(&name) && meta.is_file() => Ok(true),
        Some(_) => Err(format!("파일 종류가 올바르지 않습니다: {}", path.display())),
    }
}

fn copy_item(src: &Path, dst: &Path, name: &str) -> Result<(), String> {
    if !item_exists(src, name)? {
        return Ok(());
    }
    let from = src.join(name);
    let to = dst.join(name);
    if DIRS.contains(&name) {
        copy_dir_recursive(&from, &to)
    } else {
        fs::copy(from, to).map_err(|e| format!("{name} 복사 실패: {e}"))?;
        Ok(())
    }
}

pub(crate) fn unique_dir(parent: &Path, stem: &str) -> Result<String, String> {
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
    let base_dir = root.join(SNAPSHOT_DIR);
    ensure_no_symlink_along(root, Path::new(SNAPSHOT_DIR))?;
    fs::create_dir_all(&base_dir).map_err(|e| format!("스냅샷 루트 생성 실패: {e}"))?;
    let _guard = try_file_lock(&base_dir.join(".restore.lock"))?.ok_or("다른 공방에서 복원 중입니다.")?;
    recover_locked(root, &base_dir)?;
    let meta = save_snapshot(root, &base_dir, label)?;
    prune_old(root);
    Ok(meta)
}

fn require_project(dir: &Path) -> Result<(), String> {
    for name in ["app", "Cargo.toml"] {
        if !item_exists(dir, name)? {
            return Err(format!("필수 항목이 없습니다: {name}"));
        }
    }
    Ok(())
}

fn save_snapshot(root: &Path, base_dir: &Path, label: &str) -> Result<SnapshotMeta, String> {
    require_project(root)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let now_ms = u64::try_from(now.as_millis()).unwrap_or(u64::MAX);
    let sub_ms = now.subsec_nanos() % 1_000_000;
    let id = unique_dir(base_dir, &format!("{now_ms:016}.{sub_ms:06}-{}", sanitize_label(label)))?;
    let snap_dir = base_dir.join(&id);

    let mut meta = SnapshotMeta {
        id,
        created_at_ms: now_ms,
        label: label.to_string(),
        lockfile_absent: false,
    };
    let mut save = || {
        for name in DIRS.into_iter().chain(MANIFESTS) {
            copy_item(root, &snap_dir, name)?;
        }
        require_project(&snap_dir)?;
        meta.lockfile_absent = !item_exists(&snap_dir, "Cargo.lock")?;
        let mut record = meta_to_json(&meta);
        if meta.lockfile_absent {
            record["lockfile_absent"] = json!(true);
        }
        fs::write(snap_dir.join("meta.json"), record.to_string())
            .map_err(|e| format!("스냅샷 메타 저장 실패: {e}"))
    };
    if let Err(err) = save() {
        if ensure_no_symlink_along(root, &Path::new(SNAPSHOT_DIR).join(&meta.id)).is_ok() {
            let _ = fs::remove_dir_all(snap_dir);
        }
        return Err(err);
    }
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
    if id.starts_with('.') {
        return None;
    }
    let rel = Path::new(SNAPSHOT_DIR).join(&id).join("meta.json");
    ensure_no_symlink_along(root, &rel).ok()?;
    let path = root.join(rel);
    if !fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    require_project(path.parent()?).ok()?;
    let parsed: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    if parsed.get("id")?.as_str()? != id {
        return None;
    }
    Some(SnapshotMeta {
        id,
        created_at_ms: parsed.get("created_at_ms")?.as_u64()?,
        label: parsed.get("label")?.as_str()?.to_string(),
        lockfile_absent: parsed.get("lockfile_absent") == Some(&Value::Bool(true)),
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

pub(crate) fn validate_backup_tree(dir: &Path) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("복원 백업 읽기 실패: {e}"))? {
        let entry = entry.map_err(|e| format!("복원 백업 항목 읽기 실패: {e}"))?;
        let kind = entry.file_type().map_err(|e| format!("파일 종류 확인 실패: {e}"))?;
        if kind.is_dir() {
            validate_backup_tree(&entry.path())?;
        } else if !kind.is_file() {
            return Err(format!("복구할 수 없는 파일입니다: {}", entry.path().display()));
        }
    }
    Ok(())
}

pub(crate) struct FileLock(fs::File);

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub(crate) fn try_file_lock(path: &Path) -> Result<Option<FileLock>, String> {
    if metadata(path)?.is_some_and(|meta| !meta.is_file()) {
        return Err("잠금 경로가 일반 파일이 아닙니다.".into());
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|e| format!("잠금 파일 열기 실패: {e}"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(FileLock(file))),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(err) => Err(format!("파일 잠금 실패: {err}")),
    }
}

pub fn recover_interrupted_restore(root: &Path) -> Result<bool, String> {
    ensure_no_symlink_along(root, Path::new(SNAPSHOT_DIR))?;
    let base = root.join(SNAPSHOT_DIR);
    if metadata(&base)?.is_none() {
        return Ok(false);
    }
    let Some(_guard) = try_file_lock(&base.join(".restore.lock"))? else {
        return Ok(false);
    };
    let recovered = recover_locked(root, &base)?;
    prune_old(root);
    Ok(recovered)
}

fn recover_locked(root: &Path, base: &Path) -> Result<bool, String> {
    let finished = base.join(RESTORE_FINISHED);
    if metadata(&finished)?.is_some() {
        fs::remove_dir_all(&finished).map_err(|e| format!("지난 복원 백업 정리 실패: {e}"))?;
    }
    let entries = fs::read_dir(base).map_err(|e| format!("스냅샷 폴더 읽기 실패: {e}"))?;
    let mut backups = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("스냅샷 항목 읽기 실패: {e}"))?;
        if !entry.file_name().to_string_lossy().starts_with(RESTORE_BACKUP) {
            continue;
        }
        let path = entry.path();
        if let Some(meta) = metadata(&path)? && meta.is_dir() {
            validate_backup_tree(&path)?;
            backups.push((meta.created().or_else(|_| meta.modified()).ok(), path));
        }
    }
    backups.sort_by(|a, b| b.cmp(a));
    let mut recovered = false;
    for (_, backup) in backups {
        prepare_legacy_backup(root, &backup)?;
        recovered |= rollback(root, &backup)?;
        finish_restore(&backup, base)?;
    }
    Ok(recovered)
}

fn prepare_legacy_backup(root: &Path, backup: &Path) -> Result<(), String> {
    let staged = backup.join(".staged");
    let absent = backup.join(".absent");
    if metadata(&absent)?.is_some() || metadata(&staged)?.is_none() {
        return Ok(());
    }
    let converting = backup.join(".legacy-cleanup");
    if metadata(&converting)?.is_none() {
        let mut saw_saved = false;
        let mut saw_staged = false;
        let mut could_be_cleanup = true;
        let mut has_live_copy = false;
        let mut uncertain_manifest = false;
        for name in DIRS.into_iter().chain(MANIFESTS) {
            let saved = item_exists(backup, name)?;
            let in_stage = item_exists(&staged, name)?;
            let live = item_exists(root, name)?;
            let backed_up = saved || in_stage;
            saw_saved |= saved;
            saw_staged |= in_stage;
            has_live_copy |= live && backed_up;
            if in_stage && saw_saved {
                could_be_cleanup = false;
            }
            if MANIFESTS.contains(&name) {
                if backed_up && !live {
                    could_be_cleanup = false;
                }
                uncertain_manifest |= live && !backed_up;
            }
        }
        if !saw_staged || !could_be_cleanup {
            fs::create_dir(&absent).map_err(|e| format!("복원 기록 생성 실패: {e}"))?;
            return Ok(());
        }
        if !saw_saved || !has_live_copy || uncertain_manifest {
            return Err(format!(
                "이전 복원의 원본 위치를 확정할 수 없습니다. 프로젝트와 백업을 보존했습니다: {}",
                backup.display()
            ));
        }
        fs::create_dir(&converting).map_err(|e| format!("이전 복원 기록 생성 실패: {e}"))?;
    }
    for name in DIRS.into_iter().chain(MANIFESTS) {
        if item_exists(&staged, name)? {
            fs::rename(staged.join(name), backup.join(name))
                .map_err(|e| format!("{name} 이전 복원 백업 이관 실패: {e}"))?;
        } else if !item_exists(backup, name)? {
            fs::create_dir_all(converting.join(name)).map_err(|e| format!("복원 기록 실패: {e}"))?;
        }
    }
    fs::rename(converting, absent).map_err(|e| format!("이전 복원 기록 확정 실패: {e}"))
}

fn rollback(root: &Path, backup: &Path) -> Result<bool, String> {
    let displaced = backup.join(".displaced");
    fs::create_dir_all(&displaced).map_err(|e| format!("복구 준비 폴더 생성 실패: {e}"))?;
    let mut recovered = false;
    for name in DIRS.into_iter().chain(MANIFESTS) {
        let saved = item_exists(backup, name)?;
        let absent = metadata(&backup.join(".absent").join(name))?.is_some();
        if !saved && !absent {
            continue;
        }
        let current = root.join(name);
        if metadata(&current)?.is_some() {
            fs::rename(&current, displaced.join(name))
                .map_err(|e| format!("{name} 복원 중간본 이동 실패: {e}"))?;
            recovered = true;
        }
        if saved {
            fs::rename(backup.join(name), current)
                .map_err(|e| format!("{name} 원본 복구 실패: {e}"))?;
            recovered = true;
        }
    }
    Ok(recovered)
}

fn finish_restore(backup: &Path, base: &Path) -> Result<(), String> {
    let finished = base.join(RESTORE_FINISHED);
    fs::rename(backup, &finished).map_err(|e| format!("복원 백업 종료 처리 실패: {e}"))?;
    let _ = fs::remove_dir_all(finished);
    Ok(())
}

pub fn restore(root: &Path, id: Option<&str>) -> Result<SnapshotMeta, String> {
    ensure_no_symlink_along(root, Path::new(SNAPSHOT_DIR))?;
    let base_dir = root.join(SNAPSHOT_DIR);
    if metadata(&base_dir)?.is_none() {
        return Err("되돌릴 이전 기록이 아직 없습니다.".into());
    }
    let _guard = try_file_lock(&base_dir.join(".restore.lock"))?.ok_or("다른 공방에서 복원 중입니다.")?;
    recover_locked(root, &base_dir)?;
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
    ensure_no_symlink_along(&base_dir, Path::new(&target.id))?;
    let snap_dir = base_dir.join(&target.id);
    require_project(&snap_dir)?;

    let mut names = DIRS.to_vec();
    names.push("Cargo.toml");
    if item_exists(&snap_dir, "Cargo.lock")? || target.lockfile_absent {
        names.push("Cargo.lock");
    }
    let backup = base_dir.join(unique_dir(&base_dir, RESTORE_BACKUP)?);
    let staged = backup.join(".staged");
    let replace = || {
        let absent = backup.join(".absent");
        fs::create_dir(&absent).map_err(|e| format!("복원 기록 폴더 생성 실패: {e}"))?;
        fs::create_dir(&staged).map_err(|e| format!("복원 준비 폴더 생성 실패: {e}"))?;
        for name in &names {
            copy_item(&snap_dir, &staged, name)?;
        }
        require_project(&staged)?;
        if item_exists(root, "app")? {
            save_snapshot(root, &base_dir, "before_undo")?;
        } else {
            for name in DIRS {
                if item_exists(root, name)? {
                    validate_backup_tree(&root.join(name))?;
                }
            }
        }
        for &name in &names {
            let dst = root.join(name);
            if item_exists(root, name)? {
                fs::rename(&dst, backup.join(name))
                    .map_err(|e| format!("{name} 원본 이동 실패: {e}"))?;
            } else {
                fs::create_dir(absent.join(name))
                    .map_err(|e| format!("{name} 원본 부재 기록 실패: {e}"))?;
            }
        }
        for name in &names {
            let src = staged.join(name);
            if metadata(&src)?.is_some() {
                fs::rename(src, root.join(name)).map_err(|e| format!("{name} 복원 실패: {e}"))?;
            }
        }
        finish_restore(&backup, &base_dir)
    };
    let result = replace();
    if let Err(err) = &result {
        rollback(root, &backup)
            .and_then(|_| finish_restore(&backup, &base_dir))
            .map_err(|cause| format!("{err}. {cause}. 원본 보관 위치: {}", backup.display()))?;
    }
    prune_old(root);
    result.map(|()| target)
}

pub fn meta_to_json(meta: &SnapshotMeta) -> Value {
    json!({
        "id": meta.id,
        "created_at_ms": meta.created_at_ms,
        "label": meta.label,
    })
}
