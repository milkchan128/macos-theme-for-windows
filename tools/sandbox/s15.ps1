# 제목 표시줄을 직접 그리는 앱. 설치하지 않고 셸만 실행한다.
StartShell
function App($name, $class) {
  $line = $null
  foreach ($i in 1..40) { $line = [U]::All() | ? { $_ -match "\[$class\]" -and $_ -notmatch "'' " -and $_ -match 'cloak=0' -and $_ -notmatch '-32000|powershell\.exe' } | select -First 1; if ($line) { break }; Wait 500 }
  if (-not $line) { "$name 창 없음"; return }
  $win = [IntPtr][long]($line -split ' ')[0]
  Wait 4000; [void][U]::SetForegroundWindow($win); Wait 900
  "$line`n   띠: $(([U]::All() | ? { $_ -match 'MacThemeTitleBar' } | % { ($_ -split "''")[1] }) -join ' / ')"
  Shot $name
  $script:last = $win; $script:lb = [U]::Bounds($win)
}
# 보내면(Send) 닫는 동안 앱의 COM 호출이 막혀 그림판이 끝나지 않는다.
function Done { [void][U]::PostMessageW($last, 0x10, 0, 0); Wait 1200 }
function Try-App($name) { MoveTo ($lb.r - 22 * $K) ($lb.t + 16 * $K); Wait 500; Shot "$name-hover"; Click ($lb.r - 68 * $K) ($lb.t + 16 * $K); Wait 1000; "   확대됨 $([U]::IsZoomed($last))"; MoveTo 960 700; Wait 500; Shot "$name-max"; Done }
Start-Process msedge '--no-first-run --hide-crash-restore-bubble --new-window about:blank'; App edge 'Chrome_WidgetWin_1'; Try-App edge
Start-Process notepad; App notepad 'Notepad'; Try-App notepad
Start-Process wt; App terminal 'CASCADIA_HOSTING_WINDOW_CLASS'; Try-App terminal
Start-Process calc; App calc 'ApplicationFrameWindow'; Try-App calc
Start-Process mspaint; App paint 'MSPaintApp'; Try-App paint
Start-Process ms-settings:; App settings 'ApplicationFrameWindow'; Try-App settings
Usage
