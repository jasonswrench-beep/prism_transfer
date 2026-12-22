@echo off
rem Converts an invented SPSS study into five formats with the command line, then opens the folder they are in.
setlocal
where where >nul 2>nul || set "PATH=%SystemRoot%\System32;%SystemRoot%;%PATH%"
where cargo >nul 2>nul || set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~dp0"
echo Getting ready. The first time takes a few minutes.
cargo build -q -p transfer-cli
if errorlevel 1 (
  echo.
  echo Prism Transfer could not be built. The messages above say why.
  pause
  exit /b 1
)
if not exist try-it mkdir try-it
for %%F in (dta xlsx rds csv pstat) do (
  echo.
  echo ===== example-study.sav to example-study.%%F
  target\debug\prism-transfer-cli.exe convert tests\fixtures\example-study.sav try-it\example-study.%%F --overwrite
)
echo.
echo The new files are in the folder try-it. The lines above say what each one changed.
if not defined PRISM_NO_OPEN start "" try-it
pause
