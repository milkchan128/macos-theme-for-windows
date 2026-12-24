# 탐색기를 여섯 번 끝내 다시 뜨게 하고, 스스로 죽은 적이 있는지 센다. 설치된 상태에서 돌린다. 크래시가 0번이고 Dock과 트레이가 돌아와야 한다.
$from = Get-Date
1..6 | % { Get-Process explorer -EA 0 | Stop-Process -Force; Wait 8000 }
$n = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error'; StartTime = $from } -EA 0 | ? { $_.Properties[0].Value -match 'explorer' }).Count
"탐색기 크래시 $n 번 / 탐색기 $(@(Get-Process explorer -EA 0).Count)개 / 셸 $(@(Get-Process macos-theme -EA 0).Count)개"; Shot 1-after
