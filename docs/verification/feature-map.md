# 기능 지도 (Feature Map)

이 문서는 blockkit 의 사용자 기능마다 들어가는 길, 사전 조건, 관련 상태 이름, 동작을 증명하는 방법, 아티팩트 경로를 한 표에 모은다.
「관련 상태 이름」 열에 적은 이름은 `docs/verification/specs/<모듈>.tla` 의 `PublicStates` 와 `docs/verification/statecharts/<모듈>.md` 의 상태 차트와 1:1 로 같아야 한다. `./check` 의 「패턴」 관문이 세 곳을 견주어 어긋나면 실패로 알린다.

## 요약 수치 목표 (START -> END)

| 항목 | START | END | 확인 방법 |
|---|---|---|---|
| 기능 지도에 올린 기능 수 | 0 | 10 (`F-01`~`F-10`) | 이 문서의 기능 지도 표 |
| TLA+ 명세 모듈 수 | 0 | 1 (`SnapshotRestore.tla`) | `docs/verification/specs/*.tla` |
| 대표 상태 이름 드리프트 | 미구축 | 0건 (8개 상태 3자 1:1 일치) | `./check` 의 「패턴」 관문 |
| TLC 기본 설정 불변식 위반 | 미구축 | 0건 (5개 불변식, 5,414 상태 생성, 3,157 고유 상태, 깊이 17) | `SnapshotRestore.cfg` 실행 결과 |
| TLC 죽은 액션 | 미구축 | 0개 (17개 액션 전부 실행) | `-coverage 1` 실행 결과 |
| blockkit 시험 통과 (./check) | 14건 | 14건 통과, 실패 0건 (약 1.6s~5.3s) | `./check` 의 「결과:」 줄 |
| 도구·화면 시험 통과 (./check --self-test) | tools/check 105 + tools/studio 62 + ui 6 | tools/check 120 + tools/studio 65 + ui 6 전부 통과 | `./check --self-test` 출력 |
| lint_violations ([VERIFY-METRICS]) | 미출력 | 0건 | `./check` 의 `[VERIFY-METRICS]` |

## 기능 지도

| ID | 기능 이름 | 사용자 진입 경로 | 사전 조건 | 관련 상태 이름 (TLA+·상태차트 동일) | 동작 증명 방법 (CLI/시험/화면) | 아티팩트 경로 |
|---|---|---|---|---|---|---|
| F-01 | 인사 글 만들기 | 조립 프로그램 실행 | 이름 글자 입력 | 단일 호출(해당 없음) | `./check` 의 「시험」 관문, 블록 시험 | `blocks/greet/` |
| F-02 | 입력 한 줄 읽기 | 조립 프로그램 실행 | 터미널 입력 | 단일 호출(해당 없음) | `./check` 의 「시험」 관문, 통로 시험 | `doors/input/` |
| F-03 | 조립과 진입점 | `cargo run` 또는 실행 파일 | 블록과 통로가 이어져 있음 | 단일 호출(해당 없음) | `app/tests/` 시험 | `app/src/main.rs` |
| F-04 | 전체 점검 | `./check` | Rust 도구 설치 | 정상/차단(해당 없음) | 점검 결과의 「결과:」 줄과 `[VERIFY-METRICS]` | `check`, `tools/check/`, `target/check.html` |
| F-05 | 잠긴 자리 지킴이 | `./check --guard` | 하네스 훅 설정 | 정상/차단(해당 없음) | `tools/check/tests/gates.rs` 시험 | `tools/check/` |
| F-06 | 점검 자체 시험과 정적 감사 | `./check --self-test`, `./check --static-audit` | Rust 도구 설치 | 정상/차단(해당 없음) | `cargo test --locked --manifest-path tools/check/Cargo.toml` | `tools/check/` |
| F-07 | 공방 화면 | `./studio` | 브라우저 | - | 화면 확인, `tools/studio/tests/` 시험 | `studio`, `tools/studio/` |
| F-08 | SnapshotRestore 정상 스냅샷 복원 | `./studio` 의 되돌리기 | 저장된 스냅샷 1개 이상 | Idle -> BackingUp -> Installing -> Finishing -> Verified -> Idle | `스냅샷을_저장하고_되돌리면_이전_내용으로_복원된다`, TLC `SnapshotRestore.cfg` | `docs/verification/specs/SnapshotRestore.tla`, `docs/verification/statecharts/SnapshotRestore.md` |
| F-09 | SnapshotRestore 중단 복원 자동 롤백 | `./studio` 다시 시작 | `.restore-backup` 이 남아 있음 | BackingUp -> Interrupted -> RollingBack -> RolledBack -> Idle, Installing -> Interrupted -> RollingBack -> RolledBack -> Idle, RollingBack -> Interrupted -> RollingBack -> RolledBack -> Idle, Finishing -> Interrupted -> RollingBack -> RolledBack -> Idle | `중단된_복원_백업이_남아_있으면_시작_시_자동으로_원본을_복구한다`, `원본을_되돌리는_도중_다시_종료돼도_남은_파일과_원래_없던_항목을_복구한다`, TLC `SnapshotRestore.cfg` | `docs/verification/specs/SnapshotRestore.tla`, `docs/verification/statecharts/SnapshotRestore.md` |
| F-10 | SnapshotRestore 완료 백업 정리 재개 | `./studio` 다시 시작 | `.restore-finished` 가 남아 있음 | Finishing -> Interrupted -> Finishing -> Verified -> Idle | `완료된_복원의_백업을_정리하다_종료돼도_복원한_파일을_유지한다`, TLC `SnapshotRestore_bug.cfg` 반례 | `docs/verification/specs/SnapshotRestore.tla`, `docs/verification/statecharts/SnapshotRestore.md` |
