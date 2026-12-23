# 복구 장치: 셸 강제 종료, 탐색기 재시작, 긴급 해제
function Bar { $h=[U]::FindWindow('Shell_TrayWnd', [NullString]::Value); $all = Get-Process macos-theme -EA 0 | % Id; "procs=$($all -join ',') topTrayVisible=$([U]::IsWindowVisible($h))" }
Bar
$shell = Get-CimInstance Win32_Process -Filter "Name='macos-theme.exe'" | ? CommandLine -match '--shell'
Stop-Process -Id $shell.ProcessId -Force; Wait 250; Shot 1-killed; Wait 3000
"after kill:"; Bar; Shot 2-respawned
Stop-Process -Name explorer -Force; Wait 6000
"after explorer restart:"; Bar; Shot 3-explorer-restarted
Keys 0x11,0x12,0x10,0x7B; Wait 2500
"after emergency:"; Bar; Shot 4-emergency
Keys 0x11,0x12,0x10,0x7B; Wait 3000
"after toggle on:"; Bar; Shot 5-back
