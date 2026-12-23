# 설치 화면으로 설치
Get-Process macos-theme* -EA 0 | Stop-Process -Force; Wait 300
Copy-Item C:\mtw\macos-theme-for-windows-setup.exe C:\Users\Public\ -Force
Start-Process C:\Users\Public\macos-theme-for-windows-setup.exe
WaitWin MacThemeSetup; Wait 900
Shot 1-welcome
WinClick MacThemeSetup 352 605
Wait 700; Shot 2-progress
Wait 6000; Shot 3-done
Get-ChildItem "$env:ProgramFiles\macos-theme-for-windows" -Recurse -EA 0 | Select-Object -ExpandProperty FullName
schtasks /query /tn "macos-theme-for-windows Start" /fo list
Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\macos-theme-for-windows' -EA 0 | Format-List DisplayName, DisplayVersion, Publisher, UninstallString
WinClick MacThemeSetup 210 605; Wait 5500; Shot 4-later
