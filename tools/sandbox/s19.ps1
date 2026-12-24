# 시스템 아이콘. 설치하지 않고 셸만 실행한다. 추가 파일: icons.zip(assets/icons), 있으면 7TSP 팩 *.7z
MoveTo 960 500 # 마우스가 왼쪽 아래에 있으면 위젯 창이 떠서 화면을 가린다.
$app = New-Object -Com Shell.Application; $local = "$env:LOCALAPPDATA\macos-theme-for-windows"
function CloseAll { $app.Windows() | % { $_.Quit() }; Wait 1200 }
function Folders($name) { CloseAll; Start-Process explorer $HOME; Wait 2200; Shot "$name-home"; Start-Process explorer 'shell:MyComputerFolder'; Wait 2200; Shot "$name-pc" }
Remove-Item C:\mtw\icons, "$local\icon-cache", "$local\icon-packs" -Recurse -Force -EA 0; Remove-Item "$env:APPDATA\macos-theme-for-windows\*" -Recurse -Force -EA 0
Expand-Archive C:\mtw\icons.zip C:\mtw\icons
$t = "$HOME\내용 있는 폴더"; New-Item -ItemType Directory $t, "$HOME\빈 폴더" -Force | Out-Null; Set-Content "$t\글.txt" '안녕하세요' -Encoding UTF8
CloseAll; Start-Process explorer $HOME; Wait 2200
StartShell; Wait 7000; Shot 1-open
Folders 2-mac
CloseAll; Start-Process C:\mtw\macos-theme.exe '--settings', 'icons'; WaitWin MacThemeSettings; Wait 1500; Shot 3-settings
$pack = Get-ChildItem C:\mtw\*.7z | select -First 1
if ($pack) {
  $win = [U]::FindWindow('MacThemeSettings', [NullString]::Value); $box = New-Object U+R; [void][U]::GetWindowRect($win, [ref]$box)
  Click ($box.r - (28 + 62) * $K) ($box.t + (28 + 196) * $K); Wait 2500
  [Windows.Forms.SendKeys]::SendWait($pack.FullName); Wait 400; [Windows.Forms.SendKeys]::SendWait('{ENTER}'); Wait 12000; Shot 4-imported
  "가져온 팩: $((Get-ChildItem "$local\icon-packs" -Recurse -File).Count)개, 폴더 $((Get-ChildItem "$local\icon-packs").Count)개"
  [void][U]::PostMessageW($win, 0x10, 0, 0); Folders 5-pack
}
StopShell; Wait 2500; Folders 6-off
CloseAll; Remove-Item $t, "$HOME\빈 폴더" -Recurse
