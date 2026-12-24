# 전체 화면(F11)과 창 크기 조절. 띠가 사라졌다 돌아와야 하고, 크기를 바꾼 뒤에도 오른쪽 위에 있어야 한다.
StartShell
$old = [U]::All() | % { ($_ -split ' ')[0] }
function Bar($t) { "$t : " + (([U]::All() | ? { $_ -match 'MacThemeTitleBar.*(msedge|WindowsTerminal)' -and ($_ -split ' ')[0] -notin $old } | % { ($_ -split "'' ")[1] }) -join ' / ') }
Get-Process msedge -EA 0 | Stop-Process -Force; Start-Process msedge '--no-first-run --hide-crash-restore-bubble --new-window about:blank'; Wait 7000
$e = [IntPtr][long](([U]::All() | ? { $_ -match 'Chrome_WidgetWin_1' -and $_ -match 'Edge' } | select -First 1) -split ' ')[0]
[void][U]::ShowWindow($e, 9); Wait 800; [void][U]::SetWindowPos($e, -1, 100 * $K, 100 * $K, 800 * $K, 500 * $K, 0x40); $b = [U]::Bounds($e); Click ($b.l + 400 * $K) ($b.t + 10 * $K); Wait 1200; Bar 보통; Shot 1
Keys 0x7A; Wait 2500; Bar F11; Shot 2; Keys 0x7A; Wait 2500; Bar 돌아옴; Shot 3
$b = [U]::Bounds($e); MoveTo ($b.r - 1) ($b.b - 1); [U]::mouse_event(2, 0, 0, 0, 0); Glide ($b.r + 200 * $K) ($b.b + 60 * $K) 25; Shot 4; Glide ($b.r + 60 * $K) ($b.b + 20 * $K) 25; [U]::mouse_event(4, 0, 0, 0, 0); Wait 1200; $b = [U]::Bounds($e); "창 $($b.r)"; Bar 크기; Shot 5
Click ($b.r - 22 * $K) ($b.t + 16 * $K); Wait 1500; "빨간 단추로 닫힘 $(-not [U]::IsWindowVisible($e))"
Start-Process wt '-w new powershell -NoProfile'; Wait 5000; $t = [IntPtr][long](([U]::All() | ? { $_ -match 'CASCADIA' -and ($_ -split ' ')[0] -notin $old } | select -First 1) -split ' ')[0]
[void][U]::SetWindowPos($t, -1, 100 * $K, 100 * $K, 800 * $K, 400 * $K, 0x40); $b = [U]::Bounds($t); Click ($b.l + 500 * $K) ($b.t + 10 * $K); Wait 1200; Bar 터미널; Keys 0x12, 0x0D; Wait 2000; Bar 전체화면; Shot 6; Keys 0x12, 0x0D; Wait 2000; Bar 돌아옴; Shot 7
$b = [U]::Bounds($t); Click ($b.r - 114 * $K) ($b.t + 16 * $K); Wait 1200; "노란 단추로 최소화 $([U]::IsIconic($t))"; [void][U]::ShowWindow($t, 9); Wait 1000; Shot 8; [void][U]::PostMessageW($t, 0x10, 0, 0)
