@echo off
rem Launcher for the nexum-spec internal tool on Windows (cmd / PowerShell).
setlocal
set "BIN=%~dp0nexum-x86_64-pc-windows-msvc.exe"
if exist "%BIN%" goto run
set "BIN=%~dp0..\cli\target\release\nexum.exe"
if exist "%BIN%" goto run
set "BIN=%~dp0..\cli\target\debug\nexum.exe"
if exist "%BIN%" goto run
echo nexum: no nexum binary for Windows x64 in %~dp0. Install the plugin from a release tag, or build it: cargo build --release --manifest-path "%~dp0..\cli\Cargo.toml" 1>&2
exit /b 2
:run
"%BIN%" %*
exit /b %ERRORLEVEL%
