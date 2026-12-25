@echo off
rem CLI Workspaces build helper, for cmd.exe.
rem   build.cmd                 debug build
rem   build.cmd release         release build  -> target\release\cliws.exe
rem   build.cmd app             release build of the desktop window -> target\release\cliws-app.exe
rem   build.cmd run [args]      cargo run -- [args]
rem   build.cmd run-app         build and open the desktop window (debug)
rem   build.cmd test [name]     cargo test [name]
rem   build.cmd fmt             cargo fmt
rem   build.cmd check           fmt --check + clippy -D warnings + test
rem   build.cmd e2e             end-to-end tests in the real window (Node 22+)
rem   build.cmd eval list       evals of the skills in .claude\skills; see specs\evals.md
rem   build.cmd dist [-Tag vX.Y.Z]  release build of both + zip and release notes in dist\
rem   build.cmd clean           cargo clean
setlocal
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
  if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
  ) else (
    echo cargo not found. Install Rust first: winget install Rustlang.Rustup
    exit /b 1
  )
)

set "TASK=%~1"
if "%TASK%"=="" set "TASK=build"

rem Collect everything after the task name into ARGS.
set "ARGS="
:collect
shift
if "%~1"=="" goto dispatch
set ARGS=%ARGS% %1
goto collect

:dispatch
if /i "%TASK%"=="build"   goto build
if /i "%TASK%"=="release" goto release
if /i "%TASK%"=="app"     goto app
if /i "%TASK%"=="run"     goto run
if /i "%TASK%"=="run-app" goto runapp
if /i "%TASK%"=="test"    goto test
if /i "%TASK%"=="fmt"     goto fmt
if /i "%TASK%"=="check"   goto check
if /i "%TASK%"=="e2e"     goto e2e
if /i "%TASK%"=="eval"    goto eval
if /i "%TASK%"=="dist"    goto dist
if /i "%TASK%"=="clean"   goto clean
echo Unknown task "%TASK%". Use: build, release, app, run, run-app, test, fmt, check, e2e, eval, dist, clean
exit /b 1

:build
cargo build%ARGS%
exit /b %errorlevel%

:release
cargo build --release%ARGS%
exit /b %errorlevel%

:app
cargo build --release -p cli-workspaces-app%ARGS%
exit /b %errorlevel%

:run
cargo run --%ARGS%
exit /b %errorlevel%

:runapp
cargo run -p cli-workspaces-app%ARGS%
exit /b %errorlevel%

:test
cargo test%ARGS%
exit /b %errorlevel%

:fmt
cargo fmt --all
exit /b %errorlevel%

:check
echo == cargo fmt --check
cargo fmt --all -- --check || exit /b 1
echo == cargo clippy
cargo clippy --workspace --all-targets -- -D warnings || exit /b 1
echo == cargo test
cargo test --workspace || exit /b 1
echo == all checks passed
exit /b 0

:e2e
rem Not part of check: it opens the window. Screenshots go to target\e2e.
cargo build -p cli-workspaces-app || exit /b 1
rem One file at a time, each with a few windows (WINDOWS in desktop\e2e\window.mjs). Options must come before the files.
node --test --test-reporter=spec --test-concurrency=1%ARGS% "desktop/e2e/*.test.mjs"
exit /b %errorlevel%

:eval
rem Prepares and checks samples. It never starts an AI CLI; see specs\evals.md.
node .claude\evals\eval.mjs%ARGS%
exit /b %errorlevel%

:dist
rem scripts\dist.ps1 checks the version, builds, and writes the zip and notes.
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\dist.ps1%ARGS%
exit /b %errorlevel%

:clean
cargo clean
exit /b %errorlevel%
