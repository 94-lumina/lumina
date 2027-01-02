@echo off
rem Builds and runs the app from the sources; its settings are in rust\target\release\data.
rem In the terminal, R rebuilds and restarts it and Q quits: see run-dev.ps1.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0run-dev.ps1" %*
if errorlevel 1 pause
