@echo off
setlocal
cd /d "%~dp0forge-publisher"

if not exist "node_modules\playwright-core" (
  echo Installing playwright-core...
  call npm install --no-audit --no-fund
  if errorlevel 1 exit /b 1
)

node publish.mjs %*
set EXIT_CODE=%ERRORLEVEL%
if not "%EXIT_CODE%"=="0" pause
exit /b %EXIT_CODE%
