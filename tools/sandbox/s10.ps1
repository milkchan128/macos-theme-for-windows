# 영어 화면에서 글이 잘리지 않는지 본다.
Get-Process macos-theme* -EA 0 | Stop-Process -Force; Wait 300
$env:MTW_LANG = 'en'
(New-Object -ComObject Shell.Application).Windows() | % { $_.Quit() }
$dir = "$env:ProgramFiles\macos-theme-for-windows"
Copy-Item C:\mtw\macos-theme.exe "$dir\macos-theme.exe" -Force
Start-Process "$dir\macos-theme.exe"; Wait 2500
$i = 0
foreach ($p in 'general', 'appearance', 'dock', 'menubar', 'fonts', 'update', 'about') {
  Start-Process "$dir\macos-theme.exe" "--settings $p"; Wait 1200; Shot "p$i-$p"; $i++
}
Get-Process macos-theme | ? MainWindowTitle -match 'Settings' | Stop-Process -Force
Start-Process "$dir\macos-theme.exe" '--uninstall'; WaitWin MacThemeSetup; Wait 1000; Shot u-ask
Click 23 14; Wait 500; Shot v-menu; Keys 27
WinClick MacThemeSetup 210 605
