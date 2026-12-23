# 설치된 상태에서 설정의 모든 페이지를 찍고, 다크 모드와 되돌리기를 확인한다.
$exe = "$env:ProgramFiles\macos-theme-for-windows\macos-theme.exe"
Get-Process macos-theme, dbg, rundll32 -EA 0 | Stop-Process -Force; Wait 300
Copy-Item C:\mtw\macos-theme.exe $exe -Force
Start-Process $exe; Wait 2500
$i = 0
foreach ($p in 'general', 'appearance', 'dock', 'menubar', 'fonts', 'update', 'about') {
  Start-Process $exe "--settings $p"; Wait 1300; Shot "p$i-$p"; $i++
}
Start-Process $exe "--settings appearance"; Wait 1000
WinClick MacThemeSettings 735 82; Wait 1800; Shot q1-dark
WinClick MacThemeSettings 520 330; Wait 2500; Shot q2-night
WinClick MacThemeSettings 625 82; Wait 1500
WinClick MacThemeSettings 300 330; Wait 1500; Shot q3-auto
Usage
