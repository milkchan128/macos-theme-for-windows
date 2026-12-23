# 설정에서 테마를 껐다 켜고, 그 사이 설정 창이 계속 갱신되는지 본다.
$dir = "$env:ProgramFiles\macos-theme-for-windows"
WinClick MacThemeSetup 210 605; Wait 5000
WinClick MacThemeSettings 725 90; Wait 2500; Shot t1-off
WinClick MacThemeSettings 100 138; Wait 700; Shot t2-dock
WinClick MacThemeSettings 100 170; Wait 700; Shot t3-menubar
WinClick MacThemeSettings 100 74; Wait 700; Shot t4-general
WinClick MacThemeSettings 725 90; Wait 3500; Shot t5-on
Get-Content "$env:LOCALAPPDATA\macos-theme-for-windows\app.log" -Encoding UTF8 | Select-Object -Last 8
