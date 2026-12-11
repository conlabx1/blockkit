# SnapshotRestore 상태 차트와 TLA+ 추적

이 문서는 공방(`./studio`)의 스냅샷 복원 기능이 거치는 대표 상태와 전이를 적는다.
대표 상태 이름은 `docs/verification/specs/SnapshotRestore.tla` 의 `PublicStates`, 아래 상태 차트, `docs/verification/feature-map.md` 의 「관련 상태 이름」 열에서 똑같아야 하고, `./check` 의 「패턴」 관문이 세 곳을 견주어 어긋나면 실패로 알린다.

## 대표 상태

| 상태 | 뜻 |
|---|---|
| Idle | 복원이 돌고 있지 않고 남은 복원 백업도 없다. |
| BackingUp | 현재 프로젝트의 항목을 `.restore-backup` 으로 옮기는 중이다. |
| Installing | 스냅샷에서 준비한 항목을 제자리에 옮기는 중이다. |
| Finishing | 복원을 마치고 `.restore-finished` 표식과 백업을 정리하는 중이다. |
| Verified | 복원한 내용이 제자리에 있고 백업 정리가 끝났다. |
| Interrupted | 복원, 정리, 원복 도중에 프로세스가 끝났다. |
| RollingBack | 중단된 복원의 백업으로 원래 내용을 되돌리는 중이다. |
| RolledBack | 원래 내용으로 되돌렸고 백업 정리가 끝났다. |

## 상태 차트

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> BackingUp : 복원 시작 (BeginRestore)
    BackingUp --> Installing : 원본 백업 완료 (FinishBackupLoop)
    Installing --> Finishing : 새 파일 설치 완료 (FinishInstallLoop)
    Finishing --> Verified : 백업 정리 완료 (CleanFinished)
    Verified --> Idle : 다음 작업 대기 (AckOutcome)
    BackingUp --> Interrupted : 프로세스 중단 (Crash)
    Installing --> Interrupted : 프로세스 중단 (Crash)
    Finishing --> Interrupted : 백업 정리 중 중단 (Crash)
    RollingBack --> Interrupted : 롤백 중 재중단 (Crash)
    BackingUp --> RollingBack : 복원 중 오류로 즉시 원복 (RestoreErrorRollback)
    Installing --> RollingBack : 복원 중 오류로 즉시 원복 (RestoreErrorRollback)
    Interrupted --> Finishing : 완료 표식 감지 후 백업만 정리 (BeginRecover)
    Interrupted --> RollingBack : 중단 백업 감지 후 원복 시작 (BeginRecover)
    RollingBack --> RolledBack : 원복 및 백업 정리 완료 (RecoverCleanFinished)
    RolledBack --> Idle : 원복 확인 후 대기 복귀 (AckOutcome)
    Verified --> [*]
    RolledBack --> [*]
```

차트에 없는 같은 상태 안의 반복(`BackupStep`, `InstallStep`, `MarkFinished`, `RollbackSkipOrDisplace`, `RollbackPutBackup`, `RollbackLoopDone`, `RecoverMarkFinished`)은 대표 상태를 바꾸지 않는다.
`Interrupted --> Finishing` 으로 들어간 정리는 `RecoverCleanFinished` 로 `Verified` 에 닿는다.
원복을 마무리하다 중단된 경우에는 완료 표식이 있어도 `Interrupted --> RollingBack` 으로 돌아가서 `RolledBack` 으로 끝난다.

## 전이 추적표

| 상태 전이 | TLA+ 액션 | 구현 위치 (snapshot.rs) | 검증 Rust 시험 (studio_e2e.rs) |
|---|---|---|---|
| Idle -> BackingUp | BeginRestore | `restore` 384, 잠금 390, 백업 폴더 준비 416 | `스냅샷을_저장하고_되돌리면_이전_내용으로_복원된다`, `진행_중인_복원의_백업은_다른_공방이_가져가지_않는다` (MutualExclusion) |
| BackingUp -> Installing | BackupStep, FinishBackupLoop | 원본 이동과 부재 기록 435 | `스냅샷을_저장하고_되돌리면_이전_내용으로_복원된다`, `복원_직전_없던_잠금_파일도_되돌릴_수_있고_앱이_없으면_이전_기록으로_살린다` |
| Installing -> Finishing | InstallStep, FinishInstallLoop | 준비본 설치 445 | `스냅샷을_저장하고_되돌리면_이전_내용으로_복원된다` |
| Finishing -> Verified | MarkFinished, CleanFinished | `finish_restore` 377 | `스냅샷을_저장하고_되돌리면_이전_내용으로_복원된다` |
| Verified -> Idle | AckOutcome | 잠금 해제(`FileLock` 의 drop 233) | `스냅샷을_저장하고_되돌리면_이전_내용으로_복원된다` |
| BackingUp, Installing, Finishing, RollingBack -> Interrupted | Crash | 프로세스 종료 시 잠금 해제(`try_file_lock` 238) | `중단된_복원_백업이_남아_있으면_시작_시_자동으로_원본을_복구한다`, `원본을_되돌리는_도중_다시_종료돼도_남은_파일과_원래_없던_항목을_복구한다`, `완료된_복원의_백업을_정리하다_종료돼도_복원한_파일을_유지한다` |
| BackingUp, Installing -> RollingBack | RestoreErrorRollback | replace 오류 시 즉시 rollback 호출 453 | `스냅샷_복사가_실패하면_현재_소스와_매니페스트가_복구된다` |
| Interrupted -> Finishing | BeginRecover | `recover_locked` 270, 완료 표식 정리 272 | `완료된_복원의_백업을_정리하다_종료돼도_복원한_파일을_유지한다` |
| Interrupted -> RollingBack | BeginRecover | `recover_interrupted_restore` 256, `recover_locked` 275 | `중단된_복원_백업이_남아_있으면_시작_시_자동으로_원본을_복구한다` |
| RollingBack -> RolledBack | RollbackSkipOrDisplace, RollbackPutBackup, RollbackLoopDone, RecoverMarkFinished, RecoverCleanFinished | `rollback` 352, `finish_restore` 377 | `원본을_되돌리는_도중_다시_종료돼도_남은_파일과_원래_없던_항목을_복구한다`, `복원_직전_없던_잠금_파일도_되돌릴_수_있고_앱이_없으면_이전_기록으로_살린다` |
| RolledBack -> Idle | AckOutcome | 잠금 해제(`FileLock` 의 drop 233) | `중단된_복원_백업이_남아_있으면_시작_시_자동으로_원본을_복구한다` |

## 안전 불변식

| 이름 | 뜻 |
|---|---|
| TypeOK | 모든 변수가 정해진 값의 범위 안에 있다. |
| MutualExclusion | 한 번에 한 공방만 복원이나 원복을 진행하고, 잠금을 쓰면 진행 중인 공방이 잠금을 쥐고 있다. |
| QuiescentConsistency | 아무도 일하지 않고 백업도 없으면 프로젝트는 원래 내용이거나 스냅샷 내용이다. |
| FinishedBackupDoesNotRollback | 복원이 끝나 `.restore-finished` 가 된 백업은 복원한 내용을 유지하고 다시 원복하지 않는다. |
| NoDataLoss | 복원 백업이 남아 있는 동안 원본은 제자리나 백업 가운데 한 곳에 남고, 스냅샷에 든 항목(`target[i]` 가 `"none"` 이 아닌 항목)은 준비본이나 제자리 가운데 한 곳에 남는다. |

## TLC 검증 범위

| 설정 파일 | 바꾼 상수 | 기대 결과 | 상태 수 |
|---|---|---|---|
| `SnapshotRestore.cfg` | 기본값(공방 2개, 항목 2개, 복원 1회, 중단 2회) | 불변식 위반 없음, 죽은 액션 없음 | 5,414개 생성 / 3,157개 고유 상태, 깊이 17, 0초 (5개 불변식 위반 0건, 17개 액션 중 죽은 액션 0개) |
| `SnapshotRestore_sanity.cfg` | `SanityNeverCompletes` 추가 | 반례 발견(종료 코드 12) | 1,483개 생성 / 981개 고유 상태, 깊이 9, 0초 (반례 발견, 종료 코드 12) |
| `SnapshotRestore_bug.cfg` | `CheckFinishedMarker = FALSE` | `FinishedBackupDoesNotRollback` 반례 발견(종료 코드 12) | 2,042개 생성 / 1,341개 고유 상태, 깊이 10, 0초 (FinishedBackupDoesNotRollback 반례, 종료 코드 12) |

상태 수는 단일 워커(`-workers 1`) 실행에서 잰 값이다.

`UseLock = FALSE` 로 바꾼 임시 검증에서는 17개 생성 / 17개 고유 상태에서 `MutualExclusion` 위반이 나왔다(종료 코드 12).

초기 상태는 `Cargo.lock` 이 원래 있던 경우와 원래 없던 경우, 스냅샷에 `Cargo.lock` 이 있는 경우와 없는 경우를 모두 탐색한다.

## 재실행 명령

`blockkit/docs/verification/specs` 폴더에서 실행한다. 임시 `-metadir` 를 쓰고 지워서 저장소 안에 `states/` 폴더를 남기지 않는다.

```bash
d=$(mktemp -d) && java -XX:+UseParallelGC -cp tla2tools.jar tlc2.TLC -config SnapshotRestore.cfg -coverage 1 -workers 1 -metadir "$d" -noGenerateSpecTE SnapshotRestore.tla; rm -rf "$d"
d=$(mktemp -d) && java -cp tla2tools.jar tlc2.TLC -config SnapshotRestore_sanity.cfg -workers 1 -metadir "$d" -noGenerateSpecTE SnapshotRestore.tla; rm -rf "$d"
d=$(mktemp -d) && java -cp tla2tools.jar tlc2.TLC -config SnapshotRestore_bug.cfg -workers 1 -metadir "$d" -noGenerateSpecTE SnapshotRestore.tla; rm -rf "$d"
```
