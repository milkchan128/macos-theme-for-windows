# 대화 상자가 떠 있는 메모장에도 신호등이 다시 붙는지. 메모장은 이때 창의 크기 조절 테두리를 떼어 낸다.
Add-Type -Name G -Namespace W -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtrW(IntPtr h, int i);'
function Report($t) {
  $b = [U]::Bounds($win)
  $on = @([U]::All() | ? { $_ -match "MacThemeTitleBar" -and $_ -match " Notepad (-?\d+),(-?\d+)-(-?\d+),(-?\d+)" -and [math]::Abs([int]$Matches[3] - $b.r) -lt 20 -and [math]::Abs([int]$Matches[2] - $b.t) -lt 20 }).Count
  "$t : 크기 조절 테두리 $(([W.G]::GetWindowLongPtrW($win, -16).ToInt64() -band 0x40000) -ne 0) / 신호등 $on"
}
Get-Process Notepad -EA 0 | Stop-Process -Force; Wait 800
StartShell; $exe = (Get-Process macos-theme)[0].Path; Start-Process notepad; $line = $null
foreach ($i in 1..30) { $line = [U]::All() | ? { $_ -match '\[Notepad\]' -and $_ -match 'cloak=0' -and $_ -notmatch "'' " } | select -First 1; if ($line) { break }; Wait 500 }
$win = [IntPtr][long]($line -split ' ')[0]; [void][U]::SetForegroundWindow($win); Wait 5000; Report '평소'
[Windows.Forms.SendKeys]::SendWait('hello'); Wait 500; [Windows.Forms.SendKeys]::SendWait('^w'); Wait 2000; Report '대화 상자'
StopShell; Report '테마 끔'
Start-Process $exe '--autostart'; WaitWin MacThemeHub; Wait 9000; Report '다시 켬'; Shot 1-again
Get-Process Notepad -EA 0 | Stop-Process -Force
