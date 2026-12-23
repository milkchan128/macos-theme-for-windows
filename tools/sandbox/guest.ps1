# Sandbox 안에서 실행된다. 화면을 캡처하고 마우스·키보드를 흉내 낸 뒤 결과를 C:\out에 남긴다.
param([string]$Step)
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class U {
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
}
'@
[void][U]::SetProcessDpiAwarenessContext([IntPtr](-4))
$W = [U]::GetSystemMetrics(0); $H = [U]::GetSystemMetrics(1)
function Shot($name) {
  $b = New-Object Drawing.Bitmap $W, $H
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose()
  $b.Save("C:\out\$name.png"); $b.Dispose()
}
function MoveTo($x, $y) { [void][U]::SetCursorPos($x, $y); [U]::mouse_event(1, 1, 0, 0, 0); [U]::mouse_event(1, -1, 0, 0, 0); Start-Sleep -Milliseconds 30 }
function Glide($x, $y, $n = 12) { $p = [Windows.Forms.Cursor]::Position; 1..$n | % { MoveTo ([int]($p.X + ($x - $p.X) * $_ / $n)) ([int]($p.Y + ($y - $p.Y) * $_ / $n)) } }
function Click($x, $y) { MoveTo $x $y; [U]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 60; [U]::mouse_event(4, 0, 0, 0, 0) }
function RClick($x, $y) { MoveTo $x $y; [U]::mouse_event(8, 0, 0, 0, 0); Start-Sleep -Milliseconds 60; [U]::mouse_event(16, 0, 0, 0, 0) }
function Keys([byte[]]$k) { $k | % { [U]::keybd_event($_, 0, 0, 0) }; [array]::Reverse($k); $k | % { [U]::keybd_event($_, 0, 2, 0) } }
function Wait($ms) { Start-Sleep -Milliseconds $ms }
function Usage { Get-Process macos-theme -EA 0 | Select-Object Id, @{n='CPUs';e={[math]::Round($_.CPU,2)}}, @{n='PrivateMB';e={[math]::Round($_.PrivateMemorySize64/1MB,1)}}, @{n='WsMB';e={[math]::Round($_.WorkingSet64/1MB,1)}}, HandleCount | Format-Table | Out-String }
Start-Transcript "C:\out\guest.log" -Force | Out-Null
"screen $W x $H"
try { . "C:\mtw\$Step" } catch { "ERROR $_" }
Copy-Item "$env:LOCALAPPDATA\macos-theme-for-windows\app.log" C:\out\app.log -EA 0
Stop-Transcript | Out-Null
Set-Content C:\out\done.txt ok
