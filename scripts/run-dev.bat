@echo off
rem Builds and runs the app from the sources; its settings are in rust\target\release\data.
cd /d "%~dp0..\rust"
cargo run --release -p lumina-app %*
if errorlevel 1 pause
