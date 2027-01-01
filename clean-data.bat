@echo off
echo This DELETES everything Butterfly has saved on this Windows account:
echo   passwords, settings, history, bookmarks, open tabs, download list,
echo   cookies and logins, cache, extensions and installed site apps.
echo Files in your Downloads folder are NOT touched. This cannot be undone.
echo.
set "ok="
set /p ok=Type YES and press Enter:
if /i not "%ok%"=="YES" (
  echo Nothing was deleted.
  pause
  exit /b
)
taskkill /f /t /im butterfly.exe >nul 2>&1
timeout /t 3 /nobreak >nul

for %%F in (rusty-browser-session.txt rusty-browser-session.tmp rusty-browser-settings.json rusty-browser-passwords.dat rusty-browser-passwords.tmp rusty-engine.txt) do if exist "%APPDATA%\%%F" del /f /q "%APPDATA%\%%F"
for %%D in (rusty-extensions rusty-apps rusty-download) do if exist "%APPDATA%\%%D" rmdir /s /q "%APPDATA%\%%D"

rem Cookies, site logins and cache are kept next to the program.
for %%D in ("%~dp0target\release" "%~dp0target\debug" "%LOCALAPPDATA%\Programs\Butterfly Browser") do if exist "%%~D\butterfly.exe.WebView2" rmdir /s /q "%%~D\butterfly.exe.WebView2"

rem "Start with Windows"
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v Butterfly /f >nul 2>&1

set "left="
for %%F in (rusty-browser-session.txt rusty-browser-settings.json rusty-browser-passwords.dat) do if exist "%APPDATA%\%%F" set left=1
for %%D in ("%~dp0target\release" "%~dp0target\debug" "%LOCALAPPDATA%\Programs\Butterfly Browser") do if exist "%%~D\butterfly.exe.WebView2" set left=1
echo.
if defined left (echo Some files could not be deleted. Restart the PC and run this again.) else (echo Done. Butterfly will now start like new.)
pause
