use crate::project;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

pub struct CatalogEntry {
    pub id: &'static str,
    pub kind: &'static str,
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub rules: &'static [&'static str],
    pub files: &'static [(&'static str, &'static str)],
}

const TEXT_FILE_CARD: &str = "\
## 하는 일

지정한 경로의 텍스트 파일을 읽거나 저장한다.

## 입력

파일 경로와 저장할 글자.

## 출력

읽어 온 글자 또는 저장 완료 결과(실패 시 이유).

## 금지 사항

- [N1] 빈 파일 경로는 받지 않는다
- [N2] 없는 파일을 읽으려 하면 실패로 알린다
";

const TEXT_FILE_TOML: &str = "\
[package]
name = \"text_file\"
version = \"0.1.0\"
edition = \"2024\"
publish = false
";

const TEXT_FILE_LIB: &str = r#"use std::fs;

pub fn read_text(path: &str) -> Result<String, String> {
    if path.trim().is_empty() {
        return Err("파일 경로가 비어 있습니다.".to_string());
    }
    fs::read_to_string(path).map_err(|err| format!("파일을 읽지 못했습니다: {err}"))
}

pub fn write_text(path: &str, content: &str) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("파일 경로가 비어 있습니다.".to_string());
    }
    fs::write(path, content).map_err(|err| format!("파일을 저장하지 못했습니다: {err}"))
}
"#;

const TEXT_FILE_TEST: &str = r#"use std::env;
use std::fs;
use text_file::{read_text, write_text};

#[test]
fn n1_빈_파일_경로는_받지_않는다() {
    assert!(read_text("   ").is_err());
    assert!(write_text("", "hello").is_err());
}

#[test]
fn n2_없는_파일을_읽으려_하면_실패로_알린다() {
    let missing = env::temp_dir().join("blockkit_missing_text_file_check.txt");
    let _ = fs::remove_file(&missing);
    let path_str = missing.to_string_lossy().into_owned();
    assert!(read_text(&path_str).is_err());
}

#[test]
fn 파일을_쓰고_다시_읽을_수_있다() {
    let path = env::temp_dir().join("blockkit_text_file_roundtrip.txt");
    let path_str = path.to_string_lossy().into_owned();
    assert!(write_text(&path_str, "안녕하세요").is_ok());
    let loaded = read_text(&path_str).unwrap_or_default();
    let _ = fs::remove_file(&path);
    assert_eq!(loaded, "안녕하세요");
}
"#;

const CLOCK_CARD: &str = "\
## 하는 일

시스템 시계에서 현재 UTC 초와 날짜 숫자를 가져온다.

## 입력

없음.

## 출력

1970년 기준 현재 UTC 초(숫자) 또는 실패 이유.

## 금지 사항

- [N1] 0 이하의 잘못된 시각은 돌려주지 않는다
";

const CLOCK_TOML: &str = "\
[package]
name = \"clock\"
version = \"0.1.0\"
edition = \"2024\"
publish = false
";

const CLOCK_LIB: &str = r#"use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_unix_secs() -> Result<u64, String> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| format!("시계 값을 읽지 못했습니다: {err}"))?
        .as_secs();
    if secs == 0 {
        return Err("시계 값이 0 이하입니다.".to_string());
    }
    Ok(secs)
}
"#;

const CLOCK_TEST: &str = r#"use clock::now_unix_secs;

#[test]
fn n1_0_이하의_잘못된_시각은_돌려주지_않는다() {
    let secs = now_unix_secs().unwrap_or(0);
    assert!(secs > 0);
}
"#;

const MONEY_SPLIT_CARD: &str = "\
## 하는 일

총 금액과 인원수, 그리고 제외할 금액을 받아 사람마다 낼 돈을 원 단위로 나눈다.

## 입력

총 금액(원), 전체 인원수, 제외할 금액(선택).

## 출력

각 사람이 낼 금액 목록(원 단위 정수).

## 금지 사항

- [N1] 인원수가 0명 이하이면 계산하지 않고 거부한다
- [N2] 총 금액이나 제외 금액이 음수이면 거부한다
- [N3] 나눈 금액을 모두 더한 값은 총 금액과 1원도 어긋나지 않는다
";

const MONEY_SPLIT_TOML: &str = "\
[package]
name = \"money_split\"
version = \"0.1.0\"
edition = \"2024\"
publish = false
";

const MONEY_SPLIT_LIB: &str = r#"pub fn split_even(total: i64, people: usize) -> Result<Vec<i64>, String> {
    split_with_discount(total, 0, people)
}

pub fn split_with_discount(total: i64, excluded_amount: i64, people: usize) -> Result<Vec<i64>, String> {
    if people == 0 {
        return Err("인원수는 1명 이상이어야 합니다.".to_string());
    }
    if total < 0 || excluded_amount < 0 {
        return Err("금액은 음수일 수 없습니다.".to_string());
    }
    if excluded_amount > total {
        return Err("제외 금액이 총 금액보다 클 수 없습니다.".to_string());
    }
    let count = i64::try_from(people).map_err(|_| "인원수가 너무 큽니다.".to_string())?;
    let shared = total - excluded_amount;
    let base = shared / count;
    let remainder = shared % count;
    let mut shares = vec![base; people];
    if let Some(first) = shares.first_mut() {
        *first += remainder + excluded_amount;
    }
    Ok(shares)
}

#[cfg(test)]
mod tests {
    use super::{split_even, split_with_discount};

    #[test]
    fn n1_인원수가_0명_이하이면_계산하지_않고_거부한다() {
        assert!(split_even(10000, 0).is_err());
    }

    #[test]
    fn n2_총_금액이나_제외_금액이_음수이면_거부한다() {
        assert!(split_even(-1000, 2).is_err());
        assert!(split_with_discount(10000, -500, 2).is_err());
    }

    #[test]
    fn n3_나눈_금액을_모두_더한_값은_총_금액과_1원도_어긋나지_않는다() {
        let shares = split_with_discount(10001, 2000, 3).unwrap_or_default();
        assert_eq!(shares.len(), 3);
        let sum: i64 = shares.iter().sum();
        assert_eq!(sum, 10001);
    }
}
"#;

pub const ENTRIES: &[CatalogEntry] = &[
    CatalogEntry {
        id: "blocks/money_split",
        kind: "blocks",
        name: "money_split",
        title: "더치페이 정산 계산",
        description: "총 금액과 인원수를 받아 1원 오차 없이 낼 돈을 나눕니다.",
        rules: &[
            "인원수가 0명 이하이면 계산하지 않고 거부한다",
            "총 금액이나 제외 금액이 음수이면 거부한다",
            "나눈 금액을 모두 더한 값은 총 금액과 1원도 어긋나지 않는다",
        ],
        files: &[
            ("CARD.md", MONEY_SPLIT_CARD),
            ("Cargo.toml", MONEY_SPLIT_TOML),
            ("src/lib.rs", MONEY_SPLIT_LIB),
        ],
    },
    CatalogEntry {
        id: "doors/text_file",
        kind: "doors",
        name: "text_file",
        title: "텍스트 파일 읽기·쓰기",
        description: "메모장이나 설정 같은 글자 파일을 저장하고 다시 읽어옵니다.",
        rules: &[
            "빈 파일 경로는 받지 않는다",
            "없는 파일을 읽으려 하면 실패로 알린다",
        ],
        files: &[
            ("CARD.md", TEXT_FILE_CARD),
            ("Cargo.toml", TEXT_FILE_TOML),
            ("src/lib.rs", TEXT_FILE_LIB),
            ("tests/file_io.rs", TEXT_FILE_TEST),
        ],
    },
    CatalogEntry {
        id: "doors/clock",
        kind: "doors",
        name: "clock",
        title: "현재 시각 가져오기",
        description: "오늘 날짜나 현재 시간을 기록할 때 쓰는 시계 통로입니다.",
        rules: &["0 이하의 잘못된 시각은 돌려주지 않는다"],
        files: &[
            ("CARD.md", CLOCK_CARD),
            ("Cargo.toml", CLOCK_TOML),
            ("src/lib.rs", CLOCK_LIB),
            ("tests/clock_test.rs", CLOCK_TEST),
        ],
    },
];

pub fn list_json(root: &Path) -> Vec<Value> {
    ENTRIES
        .iter()
        .map(|entry| {
            let installed = root.join(entry.id).is_dir();
            json!({
                "id": entry.id,
                "kind": entry.kind,
                "name": entry.name,
                "title": entry.title,
                "description": entry.description,
                "rules": entry.rules,
                "installed": installed,
            })
        })
        .collect()
}

pub fn add_unit(root: &Path, id: &str) -> Result<String, String> {
    let entry = ENTRIES
        .iter()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("부품 서랍에 '{id}' 항목이 없습니다."))?;

    let unit_rel = Path::new(entry.id);
    let original = project::prepare_new_unit(root, unit_rel, entry.name)?;
    let unit_dir = root.join(unit_rel);
    let install = || {
        for (rel, content) in entry.files {
            project::ensure_no_symlink_along(root, &unit_rel.join(rel))?;
            let target = unit_dir.join(rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("폴더 생성 실패: {e}"))?;
            }
            project::atomic_write(&target, content).map_err(|e| format!("부품 파일 생성 실패: {e}"))?;
        }
        let edit = project::append_app_dependency(root, entry.kind, entry.name);
        project::update_unit_dependency(root, &original, edit)
    };
    if let Err(err) = install() {
        fs::remove_dir_all(&unit_dir).map_err(|e| format!("{err}. 부품 폴더 정리 실패: {e}"))?;
        return Err(err);
    }
    Ok(entry.title.to_string())
}
