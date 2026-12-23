# 사용법: tools\sandbox\run.ps1 -Step 단계파일.ps1 [-Fresh]
# Sandbox를 띄워(이미 있으면 재사용) 단계 파일을 실행하고 결과를 tools\sandbox\out에 모은다.
param([Parameter(Mandatory)][string]$Step, [string]$Exe = 'target\quick\macos-theme.exe', [switch]$Fresh, [int]$Timeout = 60)
$root = Resolve-Path "$PSScriptRoot\..\.."
$out = "$PSScriptRoot\out"; $in = "$out\in"
New-Item -ItemType Directory -Force $out, $in | Out-Null
$running = @((wsb list --raw | ConvertFrom-Json).WindowsSandboxEnvironments)
if ($Fresh) { $running | Where-Object Id | ForEach-Object { wsb stop --id $_.Id | Out-Null }; $running = @(); Start-Sleep 2 }
$id = $running[0].Id
$flag = "$out\connected-$id"
if (-not $id) {
  # 첫 시작은 이미지 준비 때문에 시간 초과가 날 수 있어 한 번 더 시도한다.
  foreach ($try in 1, 2) { $r = wsb start --raw 2>$null | Out-String; if ($r -match '"Id"') { $id = ($r | ConvertFrom-Json).Id; break } }
  if (-not $id) { throw 'Sandbox를 시작하지 못했습니다.' }
  $flag = "$out\connected-$id"
}
if (-not (Test-Path $flag)) {
  Remove-Item "$out\connected-*" -ErrorAction SilentlyContinue
  wsb share --id $id -f $in -s C:\mtw | Out-Null
  wsb share --id $id -f $out -s C:\out -w | Out-Null
  Start-Process wsb -ArgumentList "connect --id $id" -WindowStyle Hidden
  Start-Sleep 12
  # 일회용 Sandbox 안에서만 스마트 앱 컨트롤을 끈다. 미서명 빌드를 시험하려면 필요하고, 이 PC 본체에는 영향이 없다.
  wsb exec --id $id -r System -c 'cmd /c reg add HKLM\SYSTEM\CurrentControlSet\Control\CI\Policy /v VerifiedAndReputablePolicyState /t REG_DWORD /d 0 /f & echo.| CiTool.exe -r' | Out-Null
  New-Item $flag | Out-Null
}
Remove-Item "$out\done.txt", "$out\*.png", "$out\guest.log", "$out\app.log" -ErrorAction SilentlyContinue
Copy-Item "$PSScriptRoot\guest.ps1", $Step $in -Force
if (Test-Path "$root\$Exe") { Copy-Item "$root\$Exe" $in -Force }
$name = Split-Path $Step -Leaf
wsb exec --id $id -r ExistingLogin -c "powershell -NoProfile -ExecutionPolicy Bypass -File C:\mtw\guest.ps1 $name" | Out-Null
$until = (Get-Date).AddSeconds($Timeout)
while (-not (Test-Path "$out\done.txt") -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 300 }
Get-Content "$out\guest.log" -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -notmatch '^\*{5,}' }
Get-Content "$out\app.log" -Encoding UTF8 -ErrorAction SilentlyContinue
Get-ChildItem "$out\*.png" | Select-Object -ExpandProperty Name
