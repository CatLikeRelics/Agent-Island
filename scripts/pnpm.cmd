@echo off
setlocal
set "TASK_RUNTIME=%USERPROFILE%\.cache\codex-runtimes\codex-primary-runtime\dependencies"
if exist "%TASK_RUNTIME%\node\bin\node.exe" if exist "%TASK_RUNTIME%\node\node_modules\pnpm\bin\pnpm.mjs" goto bundled
where pnpm >nul 2>nul
if errorlevel 1 (
  echo Install Node.js 22.12+ and pnpm, then run pnpm install.
  exit /b 1
)
call pnpm %*
exit /b %ERRORLEVEL%
:bundled
set "PATH=%TASK_RUNTIME%\node\bin;%PATH%"
set "pnpm_config_pm_on_fail=ignore"
"%TASK_RUNTIME%\node\bin\node.exe" "%TASK_RUNTIME%\node\node_modules\pnpm\bin\pnpm.mjs" %*
exit /b %ERRORLEVEL%
