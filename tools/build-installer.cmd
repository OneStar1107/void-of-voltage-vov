@echo off
rem Build the NSIS installer detached from the agent tooling, so a long
rem compile cannot be killed by a tool timeout. Progress goes to %TEMP%.
set LOG=%TEMP%\nsis_build.log
set EXITF=%TEMP%\nsis_build.exit
del /q "%EXITF%" 2>nul
pushd "%~dp0..\app\src-tauri"
echo === start %DATE% %TIME% === > "%LOG%"
call npx --yes @tauri-apps/cli@latest build --bundles nsis >> "%LOG%" 2>&1
set RC=%ERRORLEVEL%
echo === EXIT=%RC% === >> "%LOG%"
echo %RC% > "%EXITF%"
popd
exit /b %RC%
