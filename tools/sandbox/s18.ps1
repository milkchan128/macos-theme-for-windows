# 앱을 켜 둔 채 DLL만 바뀌는 업데이트. -Exe로 macos-theme.exe와 내용이 다른 old.dll, new.dll을 넘긴다. 끝까지 같은 프로세스가 남고 띠가 3개여야 한다.
foreach ($f in 'old', 'new') { $d = "$env:TEMP\swap-$f"; md $d -Force | Out-Null; copy C:\mtw\macos-theme.exe $d -Force; copy "C:\mtw\$f.dll" "$d\macos-theme-frame.dll" -Force }
function Go($f) { Start-Process "$env:TEMP\swap-$f\macos-theme.exe" '--shell'; WaitWin MacThemeHub; Wait 2500 }
function See($t) { $h = ps ApplicationFrameHost, mspaint, charmap -EA 0 | % { "$($_.Name)=$($_.Id)" }; "$t : $($h -join ' ') 띠 $(([U]::All() | ? { $_ -match 'MacThemeTitleBar.*(ApplicationFrameHost|mspaint|charmap)' }).Count)" }
Start-Process calc; Start-Process mspaint; Start-Process charmap; Wait 4000
foreach ($i in 1..4) { foreach ($f in 'old', 'new') { Go $f; See "$i $f"; StopShell; Wait 2500; See "$i 해제" } }
