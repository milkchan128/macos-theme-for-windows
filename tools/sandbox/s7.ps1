# 제거: 글꼴, 배경화면, 작업 표시줄, 파일, 등록 정보가 모두 돌아오는지 본다.
$dir = "$env:ProgramFiles\macos-theme-for-windows"
$fonts = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts'
function FontState { (Get-ItemProperty $fonts).PSObject.Properties | ? Name -match '^(Segoe UI( Bold| Semibold| Variable)?|Malgun Gothic( Bold)?|macos-theme.*) \(' | % { "$($_.Name) = [$($_.Value)]" } }
FontState
Get-Process macos-theme -EA 0 | ? MainWindowTitle -match '설정|제거' | Stop-Process -Force; Wait 300

Start-Process "$dir\macos-theme.exe" '--uninstall'; WaitWin MacThemeSetup; Wait 900
Shot 1-ask
WinClick MacThemeSetup 352 605
1..8 | % { Wait 300; Shot "t$_" }; Wait 2500
Shot 2-removed
Get-Content "$env:LOCALAPPDATA\macos-theme-for-windows\app.log" -Encoding UTF8 | Select-Object -Last 12
Get-Process macos-theme* | Select-Object Id, Responding, MainWindowTitle | Out-String
FontState
WinClick MacThemeSetup 210 605; Wait 1500
Shot 3-desktop
"배경: $((Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper)"
"남은 파일:"; Get-ChildItem $dir -Recurse -EA 0 | % FullName
"사용자 폴더: $(Test-Path "$env:APPDATA\macos-theme-for-windows") $(Test-Path "$env:LOCALAPPDATA\macos-theme-for-windows")"
"목록: $(Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\macos-theme-for-windows')"
"예약 작업: $(@(Get-ScheduledTask 'macos-theme*' -EA 0).Count)"
"프로세스: $(@(Get-Process macos-theme -EA 0).Count)"
