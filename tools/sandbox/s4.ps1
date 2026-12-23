# 다시 시작한 뒤 상태 확인. 설치 완료 화면에서 다시 시작을 누른 다음 실행한다.
Shot 1-login
Get-Process macos-theme -EA 0 | Select-Object Id, StartTime | Out-String
(schtasks /query /tn "macos-theme-for-windows Start" /v /fo list | Out-String)
Start-Process explorer.exe C:\Windows; Wait 2500; Shot 2-explorer
Start-Process control.exe 'desk.cpl,,1' ; Start-Process notepad.exe; Wait 2500; Shot 3-apps
Usage
