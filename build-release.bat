@echo off
rem Builds the release version of Smooth and puts smooth.exe in the "release" folder next to this file.
setlocal
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
    echo Rust is not installed or not on PATH. Get it from https://rustup.rs
    goto :failed
)

rem Where the libraries lie on this computer, with the name of its user, is nobody else's business.
set "CARGO_DIR=%USERPROFILE%\.cargo"
if defined CARGO_HOME set "CARGO_DIR=%CARGO_HOME%"
set "CARGO_ENCODED_RUSTFLAGS=--remap-path-prefix=%CARGO_DIR%=cargo"

echo Building Smooth, release profile. The first build takes a few minutes...
cargo build --release -p smooth-shell
if errorlevel 1 (
    echo.
    echo Build failed.
    goto :failed
)

if not exist "release" mkdir "release"
copy /y "target\release\smooth.exe" "release\smooth.exe" >nul
if errorlevel 1 (
    echo.
    echo Could not copy smooth.exe into the release folder. If Smooth is running from there, quit it first:
    echo     release\smooth.exe --quit
    goto :failed
)

echo.
echo Done: %~dp0release\smooth.exe
echo Install it, or bring the installed copy up to date, with:  release\smooth.exe --install
echo Try it beside the normal taskbar with:  release\smooth.exe --try
if not defined SMOOTH_NO_PAUSE pause
exit /b 0

:failed
if not defined SMOOTH_NO_PAUSE pause
exit /b 1
