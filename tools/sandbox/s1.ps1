# 확대, 이름표, 메뉴, 앱 실행
Get-Process macos-theme -EA 0 | Stop-Process -Force; Wait 500
Copy-Item C:\mtw\macos-theme.exe C:\Users\Public\ -Force
Start-Process C:\Users\Public\macos-theme.exe; Wait 3500
MoveTo ([int]($W/2)+80) ($H-60); Glide ([int]($W/2)-60) ($H-38); Wait 700
Shot 1-magnify
RClick ([int]($W/2)-62) ($H-38); Wait 600
Shot 2-dockmenu
Keys 27; Wait 300
Click ([int]($W/2)-62) ($H-38); Wait 3500
Shot 3-explorer
Click 22 14; Wait 500; MoveTo 90 110; Wait 200
Shot 4-logomenu
Keys 27; Wait 300
Click 140 14; Wait 500
Shot 5-windowmenu
Keys 27; Wait 200
Keys 0x5B; Wait 1500
Shot 6-start
Keys 0x5B; Wait 800
Shot 7-after-start
Usage
