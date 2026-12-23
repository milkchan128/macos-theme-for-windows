# 사용법(관리자): tools\vm\create.ps1 -Name mtw-25H2 -Iso D:\macos-theme-vm\iso\25H2.iso
# 공식 평가판 ISO의 이미지를 새 가상 디스크에 풀어 자동 로그인까지 되는 시험용 VM을 만든다.
param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Iso, [string]$Root = 'D:\macos-theme-vm', [string]$Culture = 'ko-KR')
$ErrorActionPreference = 'Stop'
$vhd = "$Root\$Name.vhdx"; $cred = "$Root\password.txt"
if ((Test-Path $vhd) -or (Get-VM $Name -EA 0)) { throw "$Name 이(가) 이미 있습니다. 덮어쓰지 않습니다." }
# 암호는 이 PC에만 두고 저장소에는 넣지 않는다.
if (-not (Test-Path $cred)) { [IO.File]::WriteAllText($cred, 'Vm1!' + [guid]::NewGuid().ToString('N').Substring(0, 12)) }
$pass = [IO.File]::ReadAllText($cred)

$disk = $null; $img = $null
try {
  $img = Mount-DiskImage $Iso -PassThru; $src = ($img | Get-Volume).DriveLetter
  $sig = Get-AuthenticodeSignature "${src}:\setup.exe"
  if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') { throw "ISO 서명을 확인하지 못했습니다: $($sig.Status)" }
  New-VHD $vhd -SizeBytes 80GB -Dynamic | Out-Null
  $disk = Mount-VHD $vhd -Passthru | Get-Disk
  $disk | Initialize-Disk -PartitionStyle GPT
  $efi = $disk | New-Partition -Size 260MB -GptType '{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}' -AssignDriveLetter
  $disk | New-Partition -Size 16MB -GptType '{e3c9e316-0b5c-4db8-817d-f92df00215ae}' | Out-Null
  $win = $disk | New-Partition -UseMaximumSize -AssignDriveLetter
  $efi | Format-Volume -FileSystem FAT32 -NewFileSystemLabel System -Confirm:$false | Out-Null
  $win | Format-Volume -FileSystem NTFS -NewFileSystemLabel Windows -Confirm:$false | Out-Null
  $c = "$($win.DriveLetter):"; $e = "$($efi.DriveLetter):"
  $wim = Get-ChildItem "${src}:\sources\install.*" | Select-Object -First 1 -Expand FullName
  Expand-WindowsImage -ImagePath $wim -Index 1 -ApplyPath "$c\" -LogPath "$Root\$Name-dism.log" | Out-Null
  & "$env:SystemRoot\System32\bcdboot.exe" "$c\Windows" /s $e /f UEFI | Out-Null
  if ($LASTEXITCODE) { throw "bcdboot 실패: $LASTEXITCODE" }

  New-Item -ItemType Directory -Force "$c\Windows\Panther", "$c\mtw", "$c\out" | Out-Null
  $p = 'processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS"'
  $xml = @"
<?xml version="1.0" encoding="utf-8"?>
<unattend xmlns="urn:schemas-microsoft-com:unattend" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
<settings pass="specialize">
<component name="Microsoft-Windows-Shell-Setup" $p><ComputerName>MTW-$($Name -replace '^mtw-')</ComputerName><TimeZone>Korea Standard Time</TimeZone></component>
<component name="Microsoft-Windows-Deployment" $p><RunSynchronous>
<RunSynchronousCommand wcm:action="add"><Order>1</Order><Path>reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\OOBE /v BypassNRO /t REG_DWORD /d 1 /f</Path></RunSynchronousCommand>
<RunSynchronousCommand wcm:action="add"><Order>2</Order><Path>reg add HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU /v NoAutoUpdate /t REG_DWORD /d 1 /f</Path></RunSynchronousCommand>
<RunSynchronousCommand wcm:action="add"><Order>3</Order><Path>reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System /v ConsentPromptBehaviorAdmin /t REG_DWORD /d 0 /f</Path></RunSynchronousCommand>
<RunSynchronousCommand wcm:action="add"><Order>4</Order><Path>reg add HKLM\SOFTWARE\Policies\Microsoft\Windows\OOBE /v DisablePrivacyExperience /t REG_DWORD /d 1 /f</Path></RunSynchronousCommand>
</RunSynchronous></component>
</settings>
<settings pass="oobeSystem">
<component name="Microsoft-Windows-International-Core" $p><InputLocale>$Culture</InputLocale><SystemLocale>$Culture</SystemLocale><UILanguage>$Culture</UILanguage><UserLocale>$Culture</UserLocale></component>
<component name="Microsoft-Windows-Shell-Setup" $p>
<OOBE><HideEULAPage>true</HideEULAPage><HideOnlineAccountScreens>true</HideOnlineAccountScreens><HideWirelessSetupInOOBE>true</HideWirelessSetupInOOBE><HideOEMRegistrationScreen>true</HideOEMRegistrationScreen><ProtectYourPC>3</ProtectYourPC></OOBE>
<UserAccounts><LocalAccounts><LocalAccount wcm:action="add"><Name>tester</Name><Group>Administrators</Group><Password><Value>$pass</Value><PlainText>true</PlainText></Password></LocalAccount></LocalAccounts></UserAccounts>
<AutoLogon><Enabled>true</Enabled><LogonCount>9999</LogonCount><Username>tester</Username><Password><Value>$pass</Value><PlainText>true</PlainText></Password></AutoLogon>
<FirstLogonCommands>
<SynchronousCommand wcm:action="add"><Order>1</Order><CommandLine>powercfg /change monitor-timeout-ac 0</CommandLine></SynchronousCommand>
<SynchronousCommand wcm:action="add"><Order>2</Order><CommandLine>powercfg /change standby-timeout-ac 0</CommandLine></SynchronousCommand>
<SynchronousCommand wcm:action="add"><Order>3</Order><CommandLine>cmd /c echo ready> C:\out\ready.txt</CommandLine></SynchronousCommand>
</FirstLogonCommands>
</component>
</settings>
</unattend>
"@
  [IO.File]::WriteAllText("$c\Windows\Panther\unattend.xml", $xml, (New-Object Text.UTF8Encoding $false))
} finally {
  if ($disk) { Dismount-VHD $vhd }
  if ($img) { Dismount-DiskImage $Iso | Out-Null }
}
New-VM $Name -Generation 2 -MemoryStartupBytes 4GB -VHDPath $vhd -SwitchName 'Default Switch' -Path $Root | Out-Null
Set-VM $Name -ProcessorCount 4 -DynamicMemory -MemoryMinimumBytes 2GB -MemoryMaximumBytes 6GB -AutomaticCheckpointsEnabled $false -CheckpointType Standard -AutomaticStopAction ShutDown -AutomaticStartAction Nothing
Set-VMVideo $Name -ResolutionType Single -HorizontalResolution 1920 -VerticalResolution 1080
Start-VM $Name
"$Name 시작"
