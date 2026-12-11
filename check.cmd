@echo off
chcp 65001 >nul 2>nul
setlocal
set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
cd /d "%ROOT%" || exit /b 1
if exist ".cargo" (
  echo 프로젝트의 .cargo 폴더가 있어서 점검을 시작하지 않습니다. >&2
  exit /b 1
)
if exist "rust-toolchain" (
  echo 프로젝트의 rust-toolchain 파일이 있어서 점검을 시작하지 않습니다. >&2
  exit /b 1
)
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>nul
if errorlevel 1 (
  echo cargo 를 찾지 못했습니다. Rust 가 설치되어 있는지 확인해 주세요. >&2
  exit /b 1
)
set "SELFTEST="
for %%A in (%*) do if /i "%%~A"=="--self-test" set "SELFTEST=1"
set "NO_SELFTEST="
for %%A in (%*) do if /i "%%~A"=="--hook" set "NO_SELFTEST=1"
for %%A in (%*) do if /i "%%~A"=="--guard" set "NO_SELFTEST=1"
cargo run -q --locked --manifest-path "%ROOT%\tools\check\Cargo.toml" -- --root "%ROOT%" %*
set "CODE=%ERRORLEVEL%"
if defined NO_SELFTEST exit /b %CODE%
if not defined SELFTEST exit /b %CODE%
if not "%CODE%"=="0" if not "%CODE%"=="2" exit /b 1
if "%BLOCKKIT_IN_SELF_TEST%"=="1" exit /b %CODE%
set "BLOCKKIT_IN_SELF_TEST=1"
for %%T in (check studio) do (
  if exist "%ROOT%\tools\%%T\Cargo.toml" (
    cargo test --locked --manifest-path "%ROOT%\tools\%%T\Cargo.toml"
    if errorlevel 1 (
      echo ❌ 자체 시험: tools\%%T 의 시험이 실패했습니다.
      exit /b 1
    )
    cargo clippy --locked --manifest-path "%ROOT%\tools\%%T\Cargo.toml" --all-targets -- -D warnings
    if errorlevel 1 (
      echo ❌ 자체 시험: tools\%%T 의 린트가 실패했습니다.
      exit /b 1
    )
  )
)
exit /b %CODE%
