# 창을 끌 때 신호등이 창과 함께 움직이는지 화면에 나간 프레임으로 재고, 최대화·최소화했다 돌아온 뒤에도 제자리인지 본다. 재는 프로그램(draglag.exe)은 C:\mtw에 함께 넣는다.
StartShell
$bar = { param($x) '{0:X6}' -f ($x.R * 65536 + $x.G * 256 + $x.B) }
function Pixel($x, $y) { $b = New-Object Drawing.Bitmap 1, 1; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen([int]$x, [int]$y, 0, 0, $b.Size); $c = $b.GetPixel(0, 0); $g.Dispose(); $b.Dispose(); & $bar $c }
function Find-App($match) { foreach ($i in 1..50) { $l = [U]::All() | ? { $_ -match $match -and $_ -match 'cloak=0' -and $_ -notmatch "'' |-32000" -and ($_ -split ' ')[0] -notin $old } | select -First 1; if ($l) { return [IntPtr][long]($l -split ' ')[0] }; Wait 400 }; [IntPtr]::Zero }
# 창 왼쪽 끝에서 빨간 단추까지의 거리
function Red($win, $cy) { $b = [U]::Bounds($win); $n = $b.r - $b.l; $m = New-Object Drawing.Bitmap $n, 1; $g = [Drawing.Graphics]::FromImage($m); $g.CopyFromScreen($b.l, [int]($b.t + $cy * $K), 0, 0, $m.Size); $g.Dispose(); $x = $null; for ($i = 0; $i -lt $n; $i++) { if ($m.GetPixel($i, 0).ToArgb() -eq -41129) { $x = $i; break } }; $m.Dispose(); if ($null -eq $x) { '없음' } else { "왼쪽 $x / 오른쪽 $($n - $x)" } }
# $grab: 창 왼쪽에서 잡을 곳, $mx·$my: 본문에서 표시 색을 읽을 곳, $cy: 신호등 높이(창 왼쪽 위 기준)
function Measure-Drag($name, $win, $grab, $mx, $my, $cy = 16) {
  if ($win -eq 0) { "$name 창 없음"; return }
  # 메모장은 지난 창까지 함께 연다. 본문 색이 같아 측정에 섞이므로 다른 창은 내린다.
  [U]::All() | ? { $_ -match '\[Notepad\]' -and ($_ -split ' ')[0] -ne "$win" } | % { [void][U]::ShowWindow([IntPtr][long]($_ -split ' ')[0], 6) }
  [void][U]::SetWindowPos($win, -1, 60 * $K, 110 * $K, 760 * $K, 460 * $K, 0x40); [void][U]::SetForegroundWindow($win); Wait 2500
  $b = [U]::Bounds($win); Click ($b.l + $grab * $K) ($b.t + 10 * $K); Wait 900
  $strip = [U]::All() | ? { $_ -match 'MacThemeTitleBar' } | % { ($_ -split 'cloak=')[1] }
  $c = Pixel ($b.l + $mx * $K) ($b.t + $my * $K); Shot "$name"
  "$name 띠 cloak=$($strip -join ',') 표시 $c : " + ((& C:\mtw\draglag.exe ([int]($b.l + $grab * $K)) ([int]($b.t + 10 * $K)) ([int]($b.t + $cy * $K)) ([int]($b.t + $my * $K)) FF5F57 $c 400 2) -join "`n")
  Wait 800; $a = [U]::Bounds($win); "   옮긴 거리 $($a.l - $b.l), 크기 $($a.r - $a.l)x$($a.b - $a.t)"; Shot "$name-after"
  $r0 = Red $win $cy; [void][U]::ShowWindow($win, 3); Wait 1500; $r1 = Red $win $cy; Shot "$name-max"; [void][U]::ShowWindow($win, 9); Wait 1500; [void][U]::ShowWindow($win, 6); Wait 900; [void][U]::ShowWindow($win, 9); Wait 1800
  "   빨간 단추: $r0, 최대화 $r1, 돌아온 뒤 $(Red $win $cy)"
  [void][U]::PostMessageW($win, 0x10, 0, 0); Wait 1000; Get-Process Notepad, SystemSettings -EA 0 | Stop-Process -Force; Wait 300
}
# 다른 창의 신호등이 섞이지 않게 모두 닫고 시작한다. 이 스크립트도 터미널에서 돌고 있으므로 터미널은 두고, 시작한 뒤에 뜬 창만 고른다.
Get-Process Notepad, charmap, SystemSettings, mspaint, msedge, CalculatorApp -EA 0 | Stop-Process -Force
Get-Process powershell | ? { $_.Id -ne $PID -and $_.SessionId -gt 0 } | Stop-Process -Force
[U]::All() | ? { $_ -match '\[(MacThemeSettings|CabinetWClass)\]|To Do' } | % { [void][U]::PostMessageW([IntPtr][long]($_ -split ' ')[0], 0x10, 0, 0) }; Wait 1500
$old = [U]::All() | % { ($_ -split ' ')[0] }
Set-Content C:\mtw\form2.ps1 -Encoding UTF8 'Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form -Property @{ Text = "drag-form"; BackColor = "Magenta" }; [Windows.Forms.Application]::Run($f)'
Start-Process powershell -ArgumentList '-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File C:\mtw\form2.ps1'
Measure-Drag form (Find-App "'drag-form'") 300 200 200
Start-Process charmap; Measure-Drag charmap (Find-App 'charmap') 200 12 60
Start-Process wt '-w new powershell -NoProfile'; Measure-Drag terminal (Find-App 'CASCADIA') 500 300 250
Start-Process notepad; Measure-Drag notepad (Find-App '\[Notepad\]') 500 300 60 14
Start-Process explorer 'C:\Windows'; Measure-Drag explorer (Find-App 'CabinetWClass') 500 12 300 21
Start-Process ms-settings:; Measure-Drag settings (Find-App 'ApplicationFrameWindow') 400 12 300
Usage
