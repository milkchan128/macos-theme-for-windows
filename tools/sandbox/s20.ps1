# Dock: 기본 배치, 확대, 앱 칸, 최근 앱, 다운로드 스택, 앱이 많을 때 줄이기. 설치된 상태에서 돌린다. new.exe와 new.sig가 있으면 먼저 업데이트한다.
$dir = "$env:ProgramFiles\macos-theme-for-windows"; $exe = "$dir\macos-theme.exe"; $up = "$env:LOCALAPPDATA\macos-theme-for-windows\update"
$conf = "$env:APPDATA\macos-theme-for-windows\config.json"
function Pins($what) { $c = Get-Content $conf -Raw -Encoding UTF8 | ConvertFrom-Json; "$what | layout=$($c.dock_layout) | $(($c.dock_pins | % { ($_.launch -split '\\')[-1] -replace '_.*' }) -join ', ')" }
function Bar { $r = New-Object U+R; [void][U]::GetWindowRect([U]::FindWindow('MacThemeDockInput', [NullString]::Value), [ref]$r); $r }
$tile = 54 * $K
function Rest { MoveTo ($W / 2) 200; Wait 700 }
MoveTo ($W / 2) 300; Wait 1500; Get-Process Widgets, msedge -EA 0 | Stop-Process -Force
if (-not (Get-Process macos-theme -EA 0)) { Start-Process $exe; Wait 6000 }
Pins '이전'
if (Test-Path C:\mtw\new.exe) {
  New-Item -ItemType Directory -Force $up | Out-Null
  Copy-Item C:\mtw\new.exe "$up\macos-theme-for-windows-setup.exe" -Force; Copy-Item C:\mtw\new.sig "$up\signature" -Force
  [IO.File]::WriteAllText("$up\version", '0.7.0')
  (Start-Process $exe '--finish-update' -PassThru).WaitForExit(40000) | Out-Null; Wait 9000
}
"버전 $((Get-Item $exe).VersionInfo.ProductVersion)"; Pins '이후'
$dl = "$env:USERPROFILE\Downloads"
Copy-Item C:\Windows\Web\Wallpaper\Windows\img0.jpg "$dl\풍경 사진.jpg" -EA 0; Set-Content "$dl\회의록.txt" 'a'; Set-Content "$dl\아주 긴 이름을 가진 보고서 파일의 최종본의 최종본 2026년 12월.csv" 'a'; Copy-Item C:\Windows\System32\charmap.exe "$dl\setup.exe"
Rest; $r = Bar; "막대 $($r.l)-$($r.r)"; Shot 1-dock
Glide ($r.l + (6 * $K) + 5.5 * $tile) ($r.b - 30 * $K); Wait 700; Shot 2-hover
Click ($r.l + 6 * $K + 1.5 * $tile) ($r.b - 30 * $K); Wait 2200; Shot 3-apps; Keys 0x1B; Wait 700
Rest; Start-Process charmap; Wait 2500; Shot 4-running; Get-Process charmap | Stop-Process; Wait 1200; Shot 5-recent
$r = Bar; $x = $r.r - 6 * $K - 1.5 * $tile
Click $x ($r.b - 30 * $K); Wait 1800; "펼침 $([U]::FindWindow('MacThemeFan', [NullString]::Value) -ne 0)"; Shot 6-fan
Click $x ($r.b - 30 * $K); Wait 700; "다시 누르면 접힘 $([U]::FindWindow('MacThemeFan', [NullString]::Value) -eq 0)"
Click $x ($r.b - 30 * $K); Wait 1500; Keys 0x26; Keys 0x26; Keys 0x26; Wait 300; Shot 7-key; Keys 0x0D; Wait 2500
"고른 파일을 연 창: $([U]::All() | ? { $_ -match '회의록' })"
Rest; $r = Bar; Click ($r.l + 6 * $K + 8.5 * $tile) ($r.b - 30 * $K); Wait 350; Shot 8-bounce; Wait 5000
'charmap', 'notepad', 'mspaint', 'calc', 'msinfo32', 'winver', 'cmd', 'mstsc' | % { Start-Process $_; Wait 300 }; Wait 5000
Rest; $r = Bar; "앱이 많을 때 막대 $($r.l)-$($r.r) / 화면 $W"; Shot 9-many
$before = [U]::GetForegroundWindow(); $u = ($r.r - $r.l) / $W
MoveTo ($r.l + 40) ($r.b - 25 * $K); Wait 500; Shot 10-many-hover; Rest
$p = Get-Process macos-theme; $c = ($p | measure CPU -Sum).Sum; Wait 6000; $p | % { $_.Refresh() }; "6초 CPU $([math]::Round(($p | measure CPU -Sum).Sum - $c, 3))초"; Usage
Get-Process charmap, notepad, mspaint, CalculatorApp, msinfo32, winver, cmd, mstsc -EA 0 | Stop-Process -Force -EA 0
Remove-Item "$dl\풍경 사진.jpg", "$dl\회의록.txt", "$dl\setup.exe", "$dl\아주 긴*.csv" -EA 0
