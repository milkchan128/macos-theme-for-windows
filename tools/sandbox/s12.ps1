# 제어 센터, 알림 센터, 알림 배너. 설치하지 않고 셸만 실행한다.
$exe = 'C:\mtw\macos-theme.exe'
StartShell
function Toast($title, $body) {
  [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
  $x = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]::new()
  $x.LoadXml("<toast><visual><binding template='ToastGeneric'><text>$title</text><text>$body</text></binding></visual></toast>")
  [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe').Show([Windows.UI.Notifications.ToastNotification]::new($x))
}
function Front { $f = [U]::GetForegroundWindow(); "앞 창 $([U]::All() | ? { $_ -match "^$f " })" }
# 앞 시험에서 남은 알림을 지운다
[void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
[Windows.UI.Notifications.ToastNotificationManager]::History.Clear('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'); Wait 1500
Shot 0-start
Toast '회의 알림' '오후 3시에 디자인 회의가 있습니다. 자료를 미리 확인해 주세요.'; Wait 1500
Shot 1-toast
[U]::All() | ? { $_ -match 'CoreWindow|ShellExperience|MacTheme' }
Toast '두 번째 알림' '짧은 내용'; Wait 7000
Click ($W - 190 * $K) (14 * $K); Wait 1500; Shot 2-controls; Wait 2500; Shot 2b-controls; Front
Keys 27; Wait 400
Click ($W - 60 * $K) (14 * $K); Wait 1800; Shot 3-notes; Front
Keys 27; Wait 500; Shot 4-closed
Usage
