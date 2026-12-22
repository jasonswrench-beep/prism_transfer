@echo off
rem Runs every automatic test and the licence check, and writes docs\VALIDATION-REPORT.md.
setlocal
rem Node.js and Rust are found in their usual folders when PATH does not name them.
where where >nul 2>nul || set "PATH=%SystemRoot%\System32;%SystemRoot%;%PATH%"
where node >nul 2>nul || set "PATH=%ProgramFiles%\nodejs;%PATH%"
where cargo >nul 2>nul || set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~dp0"
python tools\run_tests.py
if errorlevel 1 (
  echo.
  echo Something failed. The report in docs\VALIDATION-REPORT.md says what.
  pause
  exit /b 1
)
echo.
echo No check failed. Checks this computer could not run are marked skipped in docs\VALIDATION-REPORT.md.
pause
