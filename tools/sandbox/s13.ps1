# 신호등 단추. 설치하지 않고 셸만 실행한다.
$exe = 'C:\mtw\macos-theme.exe'
StartShell
function Has($p) { [bool]((Get-Process -Id $p.Id -EA 0).Modules | ? ModuleName -like 'macos-theme-frame*.dll') }
function Bounds($hw) { [U]::Bounds($hw) }
Set-Content C:\mtw\form.ps1 -Encoding UTF8 @"
Add-Type -AssemblyName System.Windows.Forms
[Windows.Forms.Application]::EnableVisualStyles()
`$f = New-Object Windows.Forms.Form -Property @{ Text='시험용 창 Test'; Width=700; Height=420; StartPosition='Manual'; Left=120; Top=120 }
`$t = New-Object Windows.Forms.TextBox -Property @{ Multiline=`$true; Dock='Fill'; Text='본문' }; `$f.Controls.Add(`$t)
[Windows.Forms.Application]::Run(`$f)
"@
Get-Process powershell | ? MainWindowTitle -eq '시험용 창 Test' | Stop-Process
$form = Start-Process powershell -ArgumentList '-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File C:\mtw\form.ps1' -PassThru
$cm = Start-Process charmap -PassThru
WaitWin 'x' 0; $u=(Get-Date).AddSeconds(25); while ([U]::FindWindow([NullString]::Value, '시험용 창 Test') -eq 0 -and (Get-Date) -lt $u) { Wait 300 }; Wait 2500
$form.Refresh(); $cm.Refresh(); $hw = [U]::FindWindow([NullString]::Value, '시험용 창 Test'); $c = [U]::FindWindow([NullString]::Value, $cm.MainWindowTitle)
"form=$hw dll=$(Has $form) charmap=$c dll=$(Has $cm)"
[void][U]::SetWindowPos($cm.MainWindowHandle, 0, 900, 160, 0, 0, 5)
[void][U]::SetForegroundWindow($hw); Wait 500; Shot 1-attached
$b = Bounds $hw; "bounds $($b.l),$($b.t)-$($b.r),$($b.b)"
"hit " + ((10, 20, 40, 60, 80, 300) | % { "$_=$(Hit $hw ($b.l + $_ * $K) ($b.t + 16 * $K))" }); $at = [U]::WindowFromPoint((([long]($b.t + 16 * $K)) -shl 32) -bor [int]($b.l + 40 * $K)); "아래 창 $at (시험 창 $hw)"
MoveTo ($b.l + 40 * $K) ($b.t + 16 * $K); Wait 400; Shot 2-hover
Click ($b.l + 60 * $K) ($b.t + 16 * $K); Wait 700; "green -> zoomed=$([U]::IsZoomed($hw))"; MoveTo 900 600; Wait 300; Shot 3-max
Click (60 * $K) ((28 + 16) * $K); Wait 700; "green -> zoomed=$([U]::IsZoomed($hw))"
$b = Bounds $hw; MoveTo ($b.l + 60 * $K) ($b.t + 16 * $K); Wait 1500; Shot 4-snap; MoveTo ($b.r - 70 * $K) ($b.t + 16 * $K); Wait 1500; Shot 4b-hidden; MoveTo 900 700; Wait 500
# 배치 메뉴에서 오른쪽 절반을 고른다
$b = Bounds $hw; MoveTo ($b.l + 60 * $K) ($b.t + 16 * $K); Wait 1300; Click ($b.l + 90 * $K) ($b.t + 66 * $K); Wait 900; Shot 4c-half; $r = Bounds $hw; "half $($r.l),$($r.t)-$($r.r),$($r.b)"
# 제목 표시줄을 끌어 옮기는 도중의 화면
$b = Bounds $hw; MoveTo ($b.l + 300 * $K) ($b.t + 16 * $K); [U]::mouse_event(2, 0, 0, 0, 0); Glide ($b.l + 560 * $K) ($b.t + 260 * $K) 20; Shot 5-drag; [U]::mouse_event(4, 0, 0, 0, 0); Wait 300; Shot 6-dropped
$b = Bounds $hw; Click ($b.l + 40 * $K) ($b.t + 16 * $K); Wait 900; "yellow -> iconic=$([U]::IsIconic($hw))"; Shot 7-min
[void][U]::ShowWindow($hw, 9); Wait 700; $b = Bounds $hw; Click ($b.l + 20 * $K) ($b.t + 16 * $K); Wait 1200; "red -> alive=$(-not $form.HasExited)"
# 셸을 끄면 남은 창에서 떨어져야 한다
Usage
Start-Process $exe '--restore' -Wait; Wait 3500; $cm.Refresh(); "after restore charmap dll=$(Has $cm)"; Shot 8-restored
Stop-Process $cm, $form -EA 0
