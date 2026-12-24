# 설치 → 업데이트 → 고장 난 업데이트에서 되돌리기 → 제거를 앱을 켜 둔 채 이어서 한다. base.exe, good.*, broken.*가 있어야 한다.
$dir = "$env:ProgramFiles\macos-theme-for-windows"; $exe = "$dir\macos-theme.exe"
$up = "$env:LOCALAPPDATA\macos-theme-for-windows\update"
$fonts = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts'
function FontState { ((Get-ItemProperty $fonts).PSObject.Properties | ? Name -match '^(Segoe UI( Bold| Semibold| Variable)?|Malgun Gothic( Bold)?|macos-theme.*) \(' | % { "$($_.Name)=$($_.Value)" }) -join "`n" }
function Stage($name, $ver, [switch]$Tamper) {
  New-Item -ItemType Directory -Force $up | Out-Null
  Copy-Item "C:\mtw\$name.exe" "$up\macos-theme-for-windows-setup.exe" -Force
  Copy-Item "C:\mtw\$name.sig" "$up\signature" -Force
  if ($Tamper) { $f = [IO.File]::OpenWrite("$up\macos-theme-for-windows-setup.exe"); $f.Position = 2000; $f.WriteByte(1); $f.Close() }
  [IO.File]::WriteAllText("$up\version", $ver)
}
function State($what) {
  $strips = @([U]::All() | ? { $_ -match 'MacThemeTitleBar' } | % { ($_ -split "'' ")[1] -replace ' .*' }) -join ','
  $dll = (Get-Process explorer, charmap, notepad -EA 0 | % { $n = $_.Name; $_.Modules | ? ModuleName -like 'macos-theme-frame*' | % { "$n=$($_.ModuleName -replace 'macos-theme-frame-?')" } }) -join ' '
  "$what | 버전 $((Get-Item $exe -EA 0).VersionInfo.ProductVersion) / 목록 $((Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\macos-theme-for-windows' -EA 0).DisplayVersion) | 셸 $(@(Get-Process macos-theme -EA 0).Count)개 | 탐색기 $((Get-Process explorer).Id -join ',') | 띠 $strips | $dll"
}
$before = FontState; $paper = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper
MoveTo 960 300; Wait 1500 # 작업 표시줄 왼쪽에 마우스가 있으면 위젯 창이 떠서 설치 화면을 가린다.
Start-Process C:\mtw\base.exe; WaitWin MacThemeSetup; Wait 1500; Shot 1-welcome
WinClick MacThemeSetup 352 605; Wait 900; Shot 2-progress; Wait 14000; Shot 3-done
WinClick MacThemeSetup 210 605; Wait 7000
Start-Process charmap; Start-Process notepad; Start-Process explorer C:\Windows; Wait 7000; Shot 4-running
State '설치'
Stage good 1.0.1 -Tamper; (Start-Process $exe '--finish-update' -PassThru).WaitForExit(30000) | Out-Null; Wait 6000; State '변조한 업데이트'
Stage good 1.0.1; (Start-Process $exe '--finish-update' -PassThru).WaitForExit(30000) | Out-Null; Wait 9000; State '업데이트'; Shot 5-updated
Start-Process explorer C:\Users; Wait 4000; State '새 창'; Shot 6-new
Stage broken 1.0.2; (Start-Process $exe '--finish-update' -PassThru).WaitForExit(30000) | Out-Null; Wait 16000; State '고장 난 업데이트'; Shot 7-rollback
Get-ChildItem $dir | % { "  $($_.Name) $($_.Length)" }
Start-Process $exe '--uninstall'; WaitWin MacThemeSetup; Wait 1200; Shot 8-ask
WinClick MacThemeSetup 352 605; Wait 9000; Shot 9-removed
WinClick MacThemeSetup 210 605; Wait 2500; Shot 10-desktop
State '제거'
"글꼴 원래대로: $((FontState) -eq $before)  배경 원래대로: $((Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper -eq $paper)"
"남은 파일: $((Get-ChildItem $dir -Recurse -EA 0 | % Name) -join ', ')"
"사용자 폴더: $(Test-Path "$env:APPDATA\macos-theme-for-windows") $(Test-Path "$env:LOCALAPPDATA\macos-theme-for-windows")  예약 작업: $(@(Get-ScheduledTask 'macos-theme*' -EA 0).Count)"
"폴더 미리 보기 원래대로: $($null -eq (Get-ItemProperty 'HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\Bags\AllFolders\Shell' -EA 0).Logo)"
Get-Process charmap, notepad -EA 0 | Stop-Process -Force
