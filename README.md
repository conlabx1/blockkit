# Blockkit

Rust 기반 블록 조립식 앱 틀과 100% 로컬 웹 공방(Blockkit 공방)입니다.

Blockkit is a Rust modular application framework with an automated 8-gate safety checker (`./check`) and a 100% local visual studio (`./studio`) designed to work alongside AI coding harnesses.

## 핵심 구조

| 경로 | 역할 |
| --- | --- |
| `blocks/` | 순수 계산 블록. 파일·네트워크·시스템에 직접 닿지 않고 카드(`CARD.md`) 약속과 금지 사항 시험을 가집니다. |
| `doors/` | 외부 연결 통로. 표준 입출력, 파일, 네트워크 등 바깥과 만나는 경계를 담당합니다. |
| `app/` | 지하 기반층 조립 프레임(`app/src/main.rs`, `app/src/flows/*.rs`). 판단 로직 없이 블록과 통로만 이어 줍니다. |
| `tools/check/` | 카드, 시험, 금지 연결, 통로 경계, 패턴, 비밀 값, 장치(하네스 훅), 의존성 취약점을 검사하는 관문 도구입니다. |
| `tools/studio/` | 고층 빌딩 비주얼라이저, 약속 카드·앱 프레임 편집, 실행, 되돌리기, 프로젝트 전환, 하네스 세팅을 제공하는 로컬 웹 공방입니다. |

## 지원 환경과 동작 방식

- 지원 환경: macOS, Linux, Windows (`rustup` 필요, `rust-toolchain.toml`의 Rust 버전과 `clippy` 자동 적용)
- 선택 준비물: 의존성 취약점 검사까지 모두 통과(종료 코드 0)하려면 `cargo install cargo-audit`를 한 번 실행하세요. 없으면 해당 항목만 미점검(종료 코드 2)으로 표시됩니다.
- Windows 훅 안내: 공방(`studio.cmd`)과 점검(`check.cmd`)은 Windows 기본 터미널에서 바로 동작합니다. AI 하네스 훅(`.claude/settings.json`, `.agents/hooks.json`, `.codex/hooks.json`)을 함께 쓰려면 Git Bash(`sh`)가 필요합니다.
- 로컬 동작: 첫 빌드 시 Rust 툴체인과 크레이트를 내려받습니다. 빌드 이후 공방 UI와 서버(기본 `127.0.0.1:4173`, 사용 중이면 빈 포트 자동 선택)는 외부 CDN이나 클라우드 없이 100% 로컬에서 동작하며, 의존성 취약점 검사(`cargo audit`)만 네트워크를 사용합니다(`--offline`으로 생략 가능).
- 프로젝트 전환 주의: 공방에서 다른 프로젝트를 선택하면 해당 폴더의 `check` 스크립트가 실행되므로 신뢰할 수 있는 로컬 프로젝트만 열어 주세요.
- 외부 PR 주의: 외부에서 온 Pull Request 는 받기 전에 `check`·`check.cmd`·`studio`·`studio.cmd`·`tools/`·`.claude/`·`.codex/`·`.agents/`·`Cargo.toml`·시험 파일이 바뀌었는지부터 확인해 주세요. 점검(`./check`)과 하네스 훅은 이 파일들에 든 코드와 명령을 내 계정 권한으로 실행하므로, 돌려 봐야 하면 원래 폴더가 아닌 사본에서 돌려 주세요.

## 빠른 시작

macOS / Linux:

```sh
./check
./studio
```

Windows (`cmd` / `PowerShell`):

```bat
check.cmd
studio.cmd
```

```powershell
.\check.cmd
.\studio.cmd
```

자세한 사용법과 설계 규칙은 [사용법.md](사용법.md)를 참고하세요.

## 피드백과 기여 (Feedback & Contributions)

처음 공개하는 오픈소스 프로젝트입니다. 사용해 보시면서 느낀 점, 불편한 부분, 개선 아이디어나 설계 피드백, 버그 제보 등 어떤 의견이든 편하게 들려주세요.

- 버그 제보·기능 제안·질문: [GitHub Issues](https://github.com/conlabx1/blockkit/issues)
- 코드·문서 개선 제안: Pull Request 환영합니다.

This is my first open-source project, and I would genuinely appreciate any feedback, bug reports, design suggestions, or pull requests via GitHub Issues and PRs.

## 라이선스

이 프로젝트는 MIT 라이선스로 배포됩니다. 자세한 내용은 [LICENSE](LICENSE)를 참고하세요.
