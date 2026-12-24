# 파일 탐색기. 설치하지 않고 셸만 실행하고, XAML 화면 구조를 기록한다.
$exe = 'C:\mtw\macos-theme.exe'; $log = "$env:TEMP\macos-theme-xaml.log"
Set-Content $log '' -Encoding ASCII
StartShell
Add-Type 'using System; using System.Runtime.InteropServices; public static class S { [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r); }'
function Dark($on) {
  'AppsUseLightTheme', 'SystemUsesLightTheme' | % { Set-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize $_ ([int](-not $on)) }
  $o = [IntPtr]::Zero; [void][S]::SendMessageTimeout([IntPtr]0xffff, 0x1A, 0, 'ImmersiveColorSet', 2, 2000, [ref]$o); Wait 2500
}
Start-Process explorer 'C:\Windows'; WaitWin CabinetWClass; Wait 7000
$hw = [U]::FindWindow('CabinetWClass', [NullString]::Value); $b = [U]::Bounds($hw); "창 $hw $($b.l),$($b.t)-$($b.r),$($b.b)"
Shot 1-light
MoveTo ($b.l + 39 * $K) ($b.t + 21 * $K); Wait 400; Shot 2-hover
Click ($b.l + 59 * $K) ($b.t + 21 * $K); Wait 900; "green zoomed=$([U]::IsZoomed($hw))"; Shot 3-max
Click (58 * $K) ((28 + 20) * $K); Wait 900; "green zoomed=$([U]::IsZoomed($hw))"
Dark $true; Shot 4-dark
Dark $false; Shot 5-light
$b = [U]::Bounds($hw); Click ($b.r - 25 * $K) ($b.t + 14 * $K); Wait 700; "원래 닫기 자리를 눌러도 남아 있는지 $([U]::FindWindow('CabinetWClass', [NullString]::Value) -ne 0)"
Copy-Item $log C:\out\xaml.log
StopShell; Shot 6-restored
StartShell; Wait 2500; Shot 7-again
[void][U]::SetForegroundWindow($hw); Keys 0x11, 0x54; Wait 3000; Shot 8-newtab
Start-Process explorer 'C:\Users'; Wait 5000; Shot 9-second
$p = Get-Process explorer | sort CPU -Desc | select -First 1; $c = $p.CPU; Wait 5000; $p.Refresh(); "탐색기 5초 CPU $([math]::Round($p.CPU - $c, 3))초"; Usage
"탐색기 DLL 남음: $([bool]((Get-Process explorer).Modules | ? ModuleName -like 'macos-theme-frame*.dll'))"
Remove-Item $log; [void][U]::SendMessage($hw, 0x10, 0, 0)
