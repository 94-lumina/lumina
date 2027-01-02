@echo off
rem Builds dist\Lumina and dist\Lumina.zip. Arguments go to build_package.py.
cd /d "%~dp0.."
if not exist .venv\Scripts\python.exe (echo .venv is missing: see docs\ops\setup.md & pause & exit /b 1)
.venv\Scripts\python.exe build_package.py %*
if errorlevel 1 (pause & exit /b 1)
