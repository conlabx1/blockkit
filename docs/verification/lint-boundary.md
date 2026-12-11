# 모듈 경계와 린트 점검표

이 문서는 blockkit 이 코드의 경계와 문서의 어휘를 어떤 관문으로 지키는지 정리한다. 각 항목에는 `./check` 나 시험 가운데 위반을 실패로 알리는 장치를 함께 적는다.

## 1. Rust 계층 경계

| 계층 | 하는 일 | 막는 것 | 막는 관문 |
|---|---|---|---|
| `blocks/` | 계산과 판단 | 바깥(파일, 네트워크, 환경 변수, 시계)에 닿는 표준 라이브러리, 화면 출력, `unsafe`, 다른 블록이나 통로 가져오기 | 「통로」 관문, 「패턴」 관문 |
| `doors/` | 바깥과 닿는 통로 | 다른 블록이나 통로 가져오기, 승인되지 않은 외부 부품 | 「통로」 관문, 「의존성」 관문 |
| `app/` | 조립과 진입점 | `if`, `match`, `for` 같은 판단, 클로저 | 「통로」 관문 |

- 블록과 통로를 잇는 일은 `app/src/main.rs` 와 `app/src/flows/` 만 한다.
- 검사를 끄는 표시(`allow`, `expect`, `warn`)는 맨 위 `Cargo.toml` 의 `pattern-exceptions` 에 파일 하나와 검사 이름 하나로 적은 것만 받는다.
- 조건에 따라 코드를 빼는 표시는 시험 모듈 앞의 `#[cfg(test)]` 만 받는다.

## 2. 도구 크레이트 clippy 와 JS 시험

- [ ] `tools/check` 를 고쳤으면 `cargo test --locked --manifest-path tools/check/Cargo.toml` 을 돌린다.
- [ ] `tools/check` 와 `tools/studio` 에 `cargo clippy --all-targets --locked -- -D warnings` 를 돌려 경고 0건을 확인한다.
- [ ] `tools/studio` 의 화면 코드를 고쳤으면 `tools/studio/tests/ui.test.mjs` 를 `node --test` 로 돌린다.
- [ ] 프로젝트 쪽 패턴 검사는 `./check` 의 「패턴」 관문이 `clippy --workspace --all-targets` 로 돌리고, 위반 수는 `[VERIFY-METRICS]` 의 `lint_violations` 에 찍힌다.

## 3. 공통 상태 어휘 드리프트 검사

세 파일의 대표 상태 이름이 1:1 로 같아야 한다.

| 파일 | 읽는 자리 |
|---|---|
| `docs/verification/specs/SnapshotRestore.tla` | `PublicStates == {...}` 안의 큰따옴표 이름 |
| `docs/verification/statecharts/SnapshotRestore.md` | mermaid `stateDiagram-v2` 블록의 전이(`-->`) 줄 양쪽 상태 이름, `[*]` 와 `:` 뒤 설명은 뺀다 |
| `docs/verification/feature-map.md` | 「관련 상태 이름」 열 가운데 모듈 이름이 든 행의 영어 상태 이름 |

- 검사는 `./check` 의 「패턴」 관문 안에서 돈다(`tools/check/src/gates.rs` 의 `state_vocabulary_drift`).
- `docs/verification/specs/` 바로 아래 `.tla` 파일마다 검사한다. `.tla` 파일이 없으면 검사할 것이 없다.
- 상태 차트나 기능 지도가 없거나, 상태 이름을 찾지 못하거나, 빠진 상태와 여분 상태가 있으면 파일 경로와 상태 이름을 적어 실패로 알린다.
- 회귀 시험: `tools/check/tests/gates.rs` 의 `대표_상태_이름이_명세와_상태_차트와_기능_지도에서_같으면_패턴_관문이_통과한다`, `대표_상태_이름이_세_파일_사이에서_어긋나면_패턴_관문이_실패한다`.
- 상태를 더하거나 이름을 바꿀 때는 세 파일을 같은 변경에서 함께 고친다.

## 4. chain-home-guard static-audit 와 check-automerge 연동

- [ ] `./check --static-audit` 를 돌리면 `check` 실행기가 `chain-home-guard static-audit` 를 부르고, 실패하면 「정적 감사」 줄을 실패로 찍는다.
- [ ] `--static-audit` 를 주었는데 `chain-home-guard` 실행 파일이 없으면 `⚠️ 정적 감사: chain-home-guard 를 찾지 못해 건너뛰었습니다.` 경고를 찍고, 기존 점검의 종료 코드로 끝난다.
- [ ] `./check --static-audit` 는 기본적으로 감사 결과 0건을 기대한다. `docs/verification/` 에 신규 문서를 추가하는 작업처럼 정당한 새 마크다운이 커밋 전에 포함되어 있을 때만 `--allow-new-md` 를 넘긴다. 실행기는 다른 허용 플래그를 받지 않는다.
- [ ] `check-automerge` 는 `~/.gemini/config/plugins/chain-home/bin/chain-home-guard check-automerge` 로 실행하며, 검증 통과, `static-audit` 0건, 소규모 변경(5파일·200줄 이하), 고위험 경로 미포함의 4조건을 검사한다. 하나라도 넘으면 변경을 `MANUAL_REVIEW_REQUIRED` 로 분류한다.
- [ ] 「비밀 값」 관문이 문서에 든 토큰 꼴 문자열을 잡으므로 예제에도 실제 모양의 비밀 값을 적지 않는다.

## 5. 2회 반복 교정 규칙 승격 절차

1. 같은 종류의 교정이 처음 나오면 이 문서나 해당 카드에 한 줄로 적는다.
2. 같은 교정이 두 번째로 나오면 검사로 올린다. 결정론적으로 판단할 수 있으면 `tools/check` 관문에, 문체처럼 글을 읽어야 하는 것이면 `static-audit` 규칙에 넣는다.
3. 새 검사에는 위반을 심어 실패하는 시험과 위반이 없을 때 통과하는 시험을 함께 둔다.
4. 고친 줄을 일부러 망가뜨려 시험이 빨간불이 되는지 확인한 뒤 되돌린다.
5. 승격한 검사의 이름과 시험 이름을 이 문서의 해당 절에 적는다.
