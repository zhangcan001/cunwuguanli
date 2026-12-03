@echo off
setlocal
set "APP=%~dp0village-management.exe"
if not exist "%APP%" (
  echo Place the P6 fixture executable beside this script.
  exit /b 1
)
set "HASHFILE=%~dp0fixture-sha256.txt"
powershell.exe -NoProfile -NonInteractive -Command "$ErrorActionPreference='Stop'; $expected=[IO.File]::ReadAllText($env:HASHFILE).Trim(); if($expected -notmatch '^[0-9A-Fa-f]{64}$'){exit 1}; $sha=[Security.Cryptography.SHA256]::Create(); $file=[IO.File]::OpenRead($env:APP); try{$actual=[BitConverter]::ToString($sha.ComputeHash($file)).Replace('-',''); if($actual -ne $expected){exit 1}}finally{$file.Dispose(); $sha.Dispose()}"
if errorlevel 1 (
  echo Fixture hash missing or mismatched. Do not run a release executable.
  exit /b 1
)

if not defined TEMP exit /b 1
set "WORK=%TEMP%\VillageManagement-P6-Win7-%RANDOM%-%RANDOM%-%RANDOM%"
mkdir "%WORK%" || exit /b 1
set "VILLAGE_P0_DATA_DIR=%WORK%\data"
set "WEBVIEW2_USER_DATA_FOLDER=%WORK%\webview"
set "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--disable-background-networking --no-proxy-server"
set "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER="
if not "%~1"=="" (
  if not exist "%~1\msedgewebview2.exe" (
    echo The supplied directory does not contain msedgewebview2.exe.
    exit /b 1
  )
  set "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER=%~1"
)
ver > "%WORK%\host-version.txt"
echo Isolated P6 fixture: "%WORK%"
echo Follow the P6 Windows 7 acceptance checklist. Use synthetic data only.
pushd "%~dp0" || exit /b 1
start "" /wait "%APP%"
set "RESULT=%ERRORLEVEL%"
popd
if not "%RESULT%"=="0" exit /b %RESULT%
if not exist "%VILLAGE_P0_DATA_DIR%\database\village.db" (
  echo No isolated database was created. Do not mark the test as passed.
  exit /b 1
)
echo Application returned successfully. Record the manual test results separately.
exit /b 0
