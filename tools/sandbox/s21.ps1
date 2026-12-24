# Launchpad: Windows 키, 조합 키, 검색(영문·한글 초성), 쪽 넘기기, Dock 칸, 전체 화면 앱, 끄기. 설치된 상태에서 돌린다.
$exe = "$env:ProgramFiles\macos-theme-for-windows\macos-theme.exe"; $conf = "$env:APPDATA\macos-theme-for-windows\config.json"
function Pad { $h = [U]::FindWindow('MacThemeLaunchpad', [NullString]::Value); $h -ne 0 -and [U]::IsWindowVisible($h) }
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class F { [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n); [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  public static string Get() { var h = GetForegroundWindow(); var a = new StringBuilder(200); var b = new StringBuilder(200); GetClassNameW(h, a, 200); GetWindowTextW(h, b, 200); return "[" + a + "] " + b; } }
"@
function Fore { [F]::Get() }
# 바탕 화면을 닫으면 'Windows 종료' 창이 떠서 시험이 멈춘다.
function Close-Front { if ((Fore) -notmatch 'Progman|WorkerW') { [void][U]::PostMessageW([U]::GetForegroundWindow(), 0x10, 0, 0) } }
function Win { Keys 0x5B }
function Start-Open { (Fore) -match 'Windows\.UI\.Core\.CoreWindow' }
function Set-WinKey($on) { $c = Get-Content $conf -Raw -Encoding UTF8 | ConvertFrom-Json; $c | Add-Member win_key $on -Force; [IO.File]::WriteAllText($conf, ($c | ConvertTo-Json -Depth 6)); [void][U]::PostMessageW([U]::FindWindow('MacThemeHub', [NullString]::Value), 0x8001, 0, 0); Wait 3500 }
$b = New-Object U+R
MoveTo ($W / 2) 300; Wait 800; Get-Process Widgets, msedge, notepad, charmap -EA 0 | Stop-Process -Force
Wait 4000; Usage
$t = [Diagnostics.Stopwatch]::StartNew(); Win; while (-not (Pad) -and $t.ElapsedMilliseconds -lt 3000) { Start-Sleep -Milliseconds 5 }; "Windows 키 → 창이 뜨기까지 $($t.ElapsedMilliseconds)ms"
Wait 900; "열림 $(Pad) / 시작 메뉴 $(Start-Open) / 앞 창 $(Fore)"; Shot 1-open
[U]::mouse_event(0x800, 0, 0, -120, 0); Wait 900; Shot 2-page2
Win; Wait 700; "다시 누르면 닫힘 $(-not (Pad)) / 시작 메뉴 $(Start-Open)"; Shot 3-closed
Keys 0x5B, 0x45; Wait 3500; "Win+E 뒤 Launchpad $(Pad) / 앞 창 $(Fore)"
Get-Process explorer | % { }; Close-Front; Wait 700
Win; Wait 800; [byte[]](0x43, 0x48, 0x41, 0x52) | % { Keys $_ }; Wait 700; Shot 4-search; Keys 0x0D; Wait 2500; "char 입력 후 Enter: $(Pad) / $(Fore)"
Get-Process charmap -EA 0 | Stop-Process -Force; Wait 500
Win; Wait 800; Keys 0x15; Wait 300; [byte[]](0x41, 0x50, 0x41) | % { Keys $_; Wait 60 }; Wait 700; Shot 5-hangul; Keys 0x1B; Wait 300; Keys 0x1B; Wait 700; "Esc로 닫힘 $(-not (Pad))"
[void][U]::GetWindowRect([U]::FindWindow('MacThemeDockInput', [NullString]::Value), [ref]$b)
Click ($b.l + (6 + 81) * $K) ($b.b - 30 * $K); Wait 1000; "Dock 칸으로 열림 $(Pad)"; Shot 6-dock
Click ($b.l + (6 + 81) * $K) ($b.b - 30 * $K); Wait 700; "Dock 칸으로 닫힘 $(-not (Pad))"
Win; Wait 900; Click ($W * 0.09 + ($W * 0.82 / 7) * 0.5) (96 * $K + 40 * $K); Wait 3000; "첫 앱 누르기: $(Pad) / $(Fore)"; Close-Front; Wait 500
1..6 | % { Win; Wait 120 }; Wait 900; "빠르게 여섯 번 뒤 열림 $(Pad) / 시작 메뉴 $(Start-Open)"; if (Pad) { Win; Wait 600 }
Keys 0x11, 0x1B; Wait 1200; "Ctrl+Esc 시작 메뉴 $(Start-Open)"; Win; Wait 1200; "  이때 Windows 키: Launchpad $(Pad) / $(Fore)"; Win; Wait 900; "  한 번 더: Launchpad $(Pad)"; if (Pad) { Win; Wait 700 }
Start-Process $exe '--settings'; Wait 3000; [void][U]::SetForegroundWindow([U]::FindWindow('MacThemeSettings', [NullString]::Value)); Wait 500; $was = Fore; Win; Wait 1000; "설정 창($was)에서: Launchpad $(Pad)"; Win; Wait 900; "  다시 누르면 닫힘 $(-not (Pad)) / $(Fore)"; Close-Front; Wait 600
Set-WinKey $false; Win; Wait 1300; "끈 뒤: Launchpad $(Pad) / 시작 메뉴 $(Start-Open)"; Keys 0x1B; Wait 700; Set-WinKey $true
[IO.File]::WriteAllText('C:\mtw\full.ps1', 'Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.FormBorderStyle = "None"; $f.Text = "full"; $f.StartPosition = "Manual"; $f.Bounds = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $f.BackColor = "Black"; [Windows.Forms.Application]::Run($f)')
$q = Start-Process powershell -ArgumentList '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File C:\mtw\full.ps1' -PassThru; Wait 4000; Click ($W / 2) ($H / 2); Wait 1000
$was = Fore; Win; Wait 1300; "전체 화면 앱($was): Launchpad $(Pad) / 시작 메뉴 $(Start-Open)"; Keys 0x1B; Wait 700; $q | Stop-Process; Wait 1500
Win; Wait 900; "전체 화면이 끝난 뒤: Launchpad $(Pad)"; Win; Wait 700
MoveTo ($W / 2) 300; $p = Get-Process macos-theme; $s0 = ($p | measure CPU -Sum).Sum; Wait 6000; $p | % { $_.Refresh() }; "6초 CPU $([math]::Round(($p | measure CPU -Sum).Sum - $s0, 3))초"; Usage
