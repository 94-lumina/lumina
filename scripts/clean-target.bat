@echo off
rem Removes rust\target. The settings of the development run, in target\release\data, are kept:
rem they are set aside in rust\dev-data.kept meanwhile.
cd /d "%~dp0..\rust"
if exist dev-data.kept (echo rust\dev-data.kept is left from an earlier run: move it back first & pause & exit /b 1)
if exist target\release\data move target\release\data dev-data.kept >nul
if exist target\release\data (echo Cannot set the settings aside: close Lumina first & pause & exit /b 1)
cargo clean
set failed=%errorlevel%
if not exist dev-data.kept exit /b %failed%
if not exist target\release mkdir target\release
move dev-data.kept target\release\data >nul
if not "%failed%"=="0" pause
exit /b %failed%
