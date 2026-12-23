# Dock 자동 숨기기: 숨김, 화면 아래에서 나타남, 다시 숨김, 작업 영역 확장
$c = "$env:APPDATA\macos-theme-for-windows\config.json"
function Area { "작업 영역: $([Windows.Forms.Screen]::PrimaryScreen.WorkingArea)" }
function SetHide($on) {
  $j = Get-Content $c -Raw -Encoding UTF8 -EA 0 | ConvertFrom-Json
  if (-not $j) { $j = New-Object psobject }
  $j | Add-Member dock_autohide $on -Force
  [IO.File]::WriteAllText($c, ($j | ConvertTo-Json -Depth 8), (New-Object Text.UTF8Encoding $false))
  Get-CimInstance Win32_Process -Filter "Name='macos-theme.exe'" | ? CommandLine -match '--shell' | % { Stop-Process -Id $_.ProcessId -Force }
  Wait 2500
}
Get-Process macos-theme | ? MainWindowTitle -match '설정' | Stop-Process -Force
MoveTo 600 300; SetHide $true; Area
Shot 1-hidden
Glide 640 ($H - 1); Wait 700; Shot 2-shown
Glide 640 300; Wait 1500; Shot 3-hidden-again
SetHide $false; Area; Shot 4-off
