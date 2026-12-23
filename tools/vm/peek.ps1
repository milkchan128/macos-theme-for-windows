# 사용법(관리자): tools\vm\peek.ps1 -Name mtw-25H2  → tools\vm\out\<이름>-peek.png 에 지금 화면을 저장한다. 부팅 중에도 쓸 수 있다.
param([Parameter(Mandatory)][string]$Name, [int]$W = 1280, [int]$H = 720)
Add-Type -AssemblyName System.Drawing
$ns = 'root\virtualization\v2'
$vm = Get-WmiObject -Namespace $ns Msvm_ComputerSystem -Filter "ElementName='$Name'"
$set = $vm.GetRelated('Msvm_VirtualSystemSettingData', 'Msvm_SettingsDefineState', $null, $null, 'SettingData', 'ManagedElement', $false, $null) | Select-Object -First 1
$svc = Get-WmiObject -Namespace $ns Msvm_VirtualSystemManagementService
$r = $svc.GetVirtualSystemThumbnailImage($set.Path, $W, $H)
if (-not $r.ImageData) { "화면 없음: $($r.ReturnValue)"; return }
$b = New-Object Drawing.Bitmap $W, $H, ([Drawing.Imaging.PixelFormat]::Format16bppRgb565)
$d = $b.LockBits((New-Object Drawing.Rectangle 0, 0, $W, $H), ([Drawing.Imaging.ImageLockMode]::WriteOnly), $b.PixelFormat)
[Runtime.InteropServices.Marshal]::Copy($r.ImageData, 0, $d.Scan0, [Math]::Min($r.ImageData.Length, $d.Stride * $H)); $b.UnlockBits($d)
New-Item -ItemType Directory -Force "$PSScriptRoot\out" | Out-Null
$b.Save("$PSScriptRoot\out\$Name-peek.png"); $b.Dispose(); "저장"
