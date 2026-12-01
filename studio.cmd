@echo off
chcp 65001 >nul 2>nul
setlocal
set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
cd /d "%ROOT%" || exit /b 1
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>nul
if errorlevel 1 (
  echo cargo 를 찾지 못했습니다. Rust 가 설치되어 있는지 확인해 주세요. >&2
  exit /b 1
)
cargo run -q --locked --manifest-path "%ROOT%\tools\studio\Cargo.toml" -- --root "%ROOT%" %*
exit /b %ERRORLEVEL%
