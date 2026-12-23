# 사용법(관리자): tools\vm\run.ps1 -Name mtw-25H2 -Step tools\sandbox\s3.ps1 -Exe dist\macos-theme-for-windows-setup.exe
# VM에 로그인된 화면에서 단계 파일을 실행하고 결과를 tools\vm\out\<이름>에 모은다.
param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Step, [string[]]$Exe = @(), [int]$Timeout = 60, [string]$Root = 'D:\macos-theme-vm')
$ErrorActionPreference = 'Stop'
$repo = Resolve-Path "$PSScriptRoot\..\.."; $out = "$PSScriptRoot\out\$Name"
New-Item -ItemType Directory -Force $out | Out-Null
Get-ChildItem $out -File | Remove-Item
$cred = New-Object pscredential 'tester', (ConvertTo-SecureString ([IO.File]::ReadAllText("$Root\password.txt")) -AsPlainText -Force)
$s = New-PSSession -VMName $Name -Credential $cred
try {
  Invoke-Command $s { New-Item -ItemType Directory -Force C:\mtw, C:\out | Out-Null; Remove-Item C:\out\* -Recurse -Force -EA 0 }
  Copy-Item -ToSession $s -Force -Destination C:\mtw -Path (@("$repo\tools\sandbox\guest.ps1", $Step) + $Exe | % { (Resolve-Path $_).Path })
  # PowerShell Direct 세션에는 화면이 없으므로 로그인한 사용자의 화면에서 예약 작업으로 돌린다.
  Invoke-Command $s -ArgumentList (Split-Path $Step -Leaf) {
    param($step)
    $a = New-ScheduledTaskAction -Execute powershell.exe -Argument "-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File C:\mtw\guest.ps1 $step"
    $p = New-ScheduledTaskPrincipal -UserId tester -LogonType Interactive -RunLevel Limited
    Register-ScheduledTask mtw-step -Action $a -Principal $p -Force | Out-Null
    Start-ScheduledTask mtw-step
  }
  $until = (Get-Date).AddSeconds($Timeout)
  while ((Get-Date) -lt $until -and -not (Invoke-Command $s { Test-Path C:\out\done.txt })) { Start-Sleep -Milliseconds 400 }
  if (Invoke-Command $s { Test-Path C:\out\done.txt }) { Copy-Item -FromSession $s -Path C:\out\* -Destination $out -Recurse -Force }
  else { '시간 안에 끝나지 않았습니다.' }
} finally { Remove-PSSession $s }
Get-Content "$out\guest.log" -Encoding UTF8 -EA 0 | Select-Object -Skip 18 | ? { $_ -notmatch '^\*{5,}' }
Get-ChildItem $out -Filter *.png | Select-Object -Expand Name
