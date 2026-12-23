# 제목 표시줄이 언제나 깨끗하게 떨어지는지. 감시 프로세스까지 실제와 같은 방식으로 실행한다.
$exe = 'C:\mtw\macos-theme.exe'; $cfg = "$env:APPDATA\macos-theme-for-windows\config.json"
function Strips { @([U]::All() | ? { $_ -match 'MacThemeTitleBar' } | % { ($_ -split "'' ")[1] -replace ' cloak.*' }) -join ' / ' }
function Loaded { (Get-Process | ? { try { $_.Modules.ModuleName -like 'macos-theme-frame*.dll' } catch { $false } } | % Name | sort -Unique) -join ', ' }
function State($what) { "$what | 띠: $(Strips) | DLL: $(Loaded)" }
Start-Process $exe; WaitWin MacThemeHub; Wait 4000
Start-Process charmap; Start-Process notepad; Start-Process explorer C:\Windows; Wait 7000
State '시작'; Shot 1-start
Get-CimInstance Win32_Process -Filter "Name='macos-theme.exe'" | ? CommandLine -match '--shell' | % { Stop-Process $_.ProcessId -Force }
Wait 700; State '셸 강제 종료 직후'; Wait 6000; State '다시 시작된 뒤'; Shot 2-restarted
Keys 0x11, 0x12, 0x10, 0x7B; Wait 6000; State '긴급 해제'; Shot 3-off
Keys 0x11, 0x12, 0x10, 0x7B; Wait 6000; State '다시 켬'
function Set-Cfg($name, $v) {
  $j = Get-Content $cfg -Raw -Encoding UTF8 | ConvertFrom-Json; $j | Add-Member $name $v -Force
  [IO.File]::WriteAllText($cfg, ($j | ConvertTo-Json -Depth 8)); [void][U]::SendMessage([U]::FindWindow('MacThemeHub', [NullString]::Value), 0x8001, 0, 0); Wait 4500
}
Set-Cfg titlebar_exclude @('notepad.exe'); State '메모장 제외'
Set-Cfg titlebar_exclude @(); Set-Cfg titlebars $false; State '제목 표시줄 끔'
Set-Cfg explorer $false; State '탐색기도 끔'; Shot 4-disabled
Set-Cfg titlebars $true; Set-Cfg explorer $true; State '모두 켬'
$before = Get-Process | ? { $_.Name -in 'Notepad', 'charmap', 'explorer', 'macos-theme' } | % { @{ p = $_; c = $_.CPU } }; Wait 10000
$before | % { $_.p.Refresh(); "$($_.p.Name) 10초 CPU $([math]::Round($_.p.CPU - $_.c, 3))초" }; Usage
Get-Process charmap, notepad -EA 0 | Stop-Process -Force
Get-Process macos-theme | Stop-Process -Force; Start-Process $exe '--restore' -Wait
