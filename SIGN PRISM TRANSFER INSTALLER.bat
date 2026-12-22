@echo off
rem Builds and signs the Windows installer from a commit tagged with the version. Needs the signing setup of the other Prism apps.
setlocal
rem Node.js and Rust are found in their usual folders when PATH does not name them.
where where >nul 2>nul || set "PATH=%SystemRoot%\System32;%SystemRoot%;%PATH%"
where node >nul 2>nul || set "PATH=%ProgramFiles%\nodejs;%PATH%"
where cargo >nul 2>nul || set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0app\BUILD-INSTALLER.ps1" -Sign
if errorlevel 1 (
  echo.
  echo The installer was not built. The messages above say why.
  pause
  exit /b 1
)
echo.
echo The signed installer is in app\src-tauri\target\release\bundle\nsis.
pause
