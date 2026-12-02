@echo off
setlocal
set "WORK=%TEMP%\VillageManagement-P0-Win7-%RANDOM%-%RANDOM%"
mkdir "%WORK%" || exit /b 1
set "VILLAGE_P0_DATA_DIR=%WORK%\data"
set "WEBVIEW2_USER_DATA_FOLDER=%WORK%\webview"
set "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--disable-background-networking --no-proxy-server"
if not "%~1"=="" (
  if not exist "%~1\msedgewebview2.exe" (
    echo Could not find msedgewebview2.exe in the supplied runtime directory.
    exit /b 1
  )
  set "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER=%~1"
)
pushd "%~dp0" || exit /b 1
p0-core-tests.exe --test-threads=1 --nocapture > "%WORK%\core-tests.txt" 2>&1
if errorlevel 1 goto failed
p0-spreadsheet-tests.exe --test-threads=1 --nocapture > "%WORK%\spreadsheet-tests.txt" 2>&1
if errorlevel 1 goto failed
echo Confirm that SQLCipher 4.10.0 and database schema 2 are displayed.
echo Close the window to check reopening the same synthetic database.
start "" /wait "%~dp0village-management.exe"
if errorlevel 1 goto failed
if not exist "%VILLAGE_P0_DATA_DIR%\database\village.db" goto failed
start "" /wait "%~dp0village-management.exe"
if errorlevel 1 goto failed
echo Logs and fixture: "%WORK%"
popd
exit /b 0
:failed
echo Fixture failed. Logs and fixture: "%WORK%"
popd
exit /b 1
