@echo off
powershell -NoProfile -Command "$ids = (Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'rusty-browser.exe' -or ($_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -like '*rusty-browser*') }).ProcessId; $m = @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess }); '{0} processes, {1:N0} MB' -f $m.Count, (($m | Measure-Object WorkingSetPrivate -Sum).Sum / 1MB)"
pause
