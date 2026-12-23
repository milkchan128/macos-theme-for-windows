# Dock 확대, 앱 실행, 창 메뉴, 트레이 아이콘, 전체 화면, 유휴 자원
WinClick MacThemeSetup 210 605; Wait 4500
Get-Process macos-theme | ? MainWindowTitle -match '설정' | Stop-Process -Force
MoveTo 760 700; Glide 650 785; Wait 700; Shot 1-magnify
MoveTo 600 500; Wait 500
Click 595 785; Wait 3000; Shot 2-explorer
Click 142 14; Wait 500; Shot 3-windowmenu
Keys 27; Wait 200
Click 23 14; Wait 500; Shot 4-logomenu; Keys 27; Wait 200
$n = New-Object Windows.Forms.NotifyIcon; $n.Icon = [Drawing.SystemIcons]::Shield; $n.Text = '시험'; $n.add_MouseClick({ param($s, $e) "트레이 클릭 $($e.Button)" | Out-File C:\out\tray.txt -Encoding utf8 }); $n.Visible = $true
$u = (Get-Date).AddMilliseconds(900); while ((Get-Date) -lt $u) { [Windows.Forms.Application]::DoEvents(); Wait 30 }
Shot 5-tray
MoveTo 1072 14; Wait 400; [U]::mouse_event(2,0,0,0,0); [U]::mouse_event(4,0,0,0,0)
$f = New-Object Windows.Forms.Form; $f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.Bounds = New-Object Drawing.Rectangle 0, 0, $W, $H; $f.BackColor = 'DarkGreen'
$f.Show(); $f.Activate(); $u = (Get-Date).AddMilliseconds(1200); while ((Get-Date) -lt $u) { [Windows.Forms.Application]::DoEvents(); Wait 30 }
Shot 6-fullscreen
$f.Close(); $n.Dispose(); Wait 900; Shot 7-back
$c = "$env:APPDATA\macos-theme-for-windows\config.json"
MoveTo 600 400; Wait 1000
$a = Get-Process macos-theme | Measure-Object CPU -Sum; Wait 10000; $b = Get-Process macos-theme | Measure-Object CPU -Sum
"유휴 CPU: $([math]::Round(($b.Sum - $a.Sum) / 10 * 100, 3))% (코어 하나 기준)"
Usage
