@echo off
cd /d "%~dp0"
cargo build --release
if errorlevel 1 (
  echo.
  echo BUILD FAILED. Copy the errors above and send them.
  pause
  exit /b 1
)
powershell -NoProfile -Command "$dll = Get-ChildItem 'target', ($env:USERPROFILE + '\.cargo\registry\src') -Recurse -Filter WebView2Loader.dll -ErrorAction SilentlyContinue | Where-Object { $_.Directory.Name -eq 'x64' } | Select-Object -First 1; if (-not $dll) { exit 1 }; Copy-Item $dll.FullName 'target\release\' -Force"
if not exist "target\release\WebView2Loader.dll" (
  echo.
  echo Could not find WebView2Loader.dll. Send a screenshot of this window.
  pause
  exit /b 1
)
echo.
echo Done. Rusty is in target\release and WebView2Loader.dll is next to it.
start "" "target\release\rusty-browser.exe"
pause
