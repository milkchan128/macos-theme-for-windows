# 업데이트 적용, 서명 검사, 되돌리기. in 폴더에 good-*, broken-* 파일이 있어야 한다.
$dir = "$env:ProgramFiles\macos-theme-for-windows"; $exe = "$dir\macos-theme.exe"
$up = "$env:LOCALAPPDATA\macos-theme-for-windows\update"
function Stage($name, $ver, [switch]$Tamper) {
  New-Item -ItemType Directory -Force $up | Out-Null
  Copy-Item "C:\mtw\$name.exe" "$up\macos-theme-for-windows-setup.exe" -Force
  Copy-Item "C:\mtw\$name.sig" "$up\signature" -Force
  if ($Tamper) { $f = [IO.File]::OpenWrite("$up\macos-theme-for-windows-setup.exe"); $f.Position = 2000; $f.WriteByte(1); $f.Close() }
  [IO.File]::WriteAllText("$up\version", $ver)
}
function Ver { (Get-Item $exe).VersionInfo.ProductVersion + ' / 목록 ' + (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\macos-theme-for-windows').DisplayVersion }
Get-Process macos-theme, dbg -EA 0 | Stop-Process -Force; Wait 300
Copy-Item C:\mtw\macos-theme.exe $exe -Force
Start-Process $exe; Wait 2000
"처음: $(Ver)"
Stage good 0.1.1 -Tamper; (Start-Process $exe '--finish-update' -PassThru).WaitForExit(20000) | Out-Null; Wait 1500
"변조: $(Ver)"
Stage good 0.1.1; (Start-Process $exe '--finish-update' -PassThru).WaitForExit(20000) | Out-Null; Wait 2500
"정상: $(Ver) 실행 $(@(Get-Process macos-theme -EA 0).Count)개"
Stage broken 0.1.2; (Start-Process $exe '--finish-update' -PassThru).WaitForExit(20000) | Out-Null; Wait 9000
"고장: $(Ver) 실행 $(@(Get-Process macos-theme -EA 0).Count)개"
Shot 1-after; Usage
