<p align="center"><img src="assets/logo.png" width="96" alt=""></p>
<h1 align="center">macos-theme-for-windows</h1>
<p align="center">Windows 11을 macOS Golden Gate 스타일로 바꾸는 가벼운 테마<br>A lightweight macOS Golden Gate look for Windows 11</p>

![Dock, 메뉴 막대, 파일 탐색기, 제어 센터](docs/desktop.png)

![Windows 키로 여는 Launchpad](docs/launchpad.png)

<sub>그래픽 가속이 없는 가상 머신에서 찍은 화면입니다. 실제 PC에서는 Dock과 메뉴 막대 뒤의 창까지 흐리게 비칩니다.</sub>

> **비공식 프로젝트입니다.** Apple Inc., Microsoft와 관련이 없으며 두 회사의 글꼴, 아이콘, 배경화면을 포함하지 않습니다. macOS, Golden Gate, Apple 로고는 Apple Inc.의, Windows는 Microsoft의 상표입니다.

[English](#english)

## 무엇이 바뀌나요

- **Dock**: 기본 작업 표시줄을 대신합니다. 아이콘은 새 Mac의 Dock과 같은 순서로 놓이고, 자주 쓰는 앱은 macOS 느낌의 아이콘으로 보입니다. 확대 효과, 드래그로 순서 바꾸기, 앱 고정, 최근 사용한 앱, 다운로드 스택, 자동 숨기기를 지원합니다.
- **Launchpad**: Windows 키를 누르면 바로 열립니다. 글자를 치면 앱을 찾으며 한글은 초성만 쳐도 됩니다. 시작 메뉴는 `Ctrl + Esc`로 엽니다.
- **메뉴 막대**: 시계, 소리, 네트워크, 배터리, 한/영 상태와 다른 앱의 트레이 아이콘을 보여 줍니다. 전체 화면 앱에서는 Dock과 함께 사라집니다.
- **신호등 단추**: 창의 닫기·최소화·확대 단추를 빨강·노랑·초록으로 바꿉니다. 초록 단추에 잠시 머물면 화면 절반, 채우기 같은 배치 메뉴가 열립니다.
- **파일 탐색기**: 탭 줄 왼쪽에 신호등을 넣고 도구 막대와 주소 표시줄을 같은 분위기로 다듬습니다.
- **시스템 아이콘**: 폴더, 드라이브, 휴지통, 문서 아이콘을 macOS 느낌의 [MacTahoe](https://github.com/vinceliuice/MacTahoe-icon-theme) 아이콘으로 바꿉니다. 받아 둔 7TSP 아이콘팩(.7z)을 불러와 쓸 수도 있습니다. 시스템 파일은 바꾸지 않습니다.
- **제어 센터와 알림 센터**: 메뉴 막대 오른쪽에서 열립니다. 네트워크, Bluetooth, 집중 모드, 밝기, 소리, 재생 중인 음악을 유리 단추로 다룹니다. 알림 배너는 화면 오른쪽 위에 뜹니다.
- **Liquid Glass**: Dock과 메뉴 막대, 패널에 쓰는, 뒤 배경이 흐리게 비치고 가장자리가 빛나는 유리 재질입니다. 배경 밝기에 따라 글자색이 바뀝니다. Windows의 투명 효과를 끄면 불투명하게 그립니다.
- **글꼴**: PC에 Apple SD Gothic Neo가 설치되어 있으면 그 글꼴을, 없으면 Pretendard를 Windows 전체에 적용합니다.
- **설정 앱**: 라이트/다크, 강조 색상, Liquid Glass 투명도, 배경화면, Dock과 메뉴 막대를 바꿉니다.
- **자동 업데이트**: 하루에 한 번 확인하고, 서명이 맞는 파일만 다음 로그인 때 설치합니다. 새 버전이 계속 실패하면 이전 버전으로 돌아갑니다.

### 신호등이 붙는 앱

| 앱 | 모습 |
|---|---|
| 기본 제목 표시줄을 쓰는 앱 | 왼쪽 신호등, 가운데 제목 |
| 파일 탐색기 | 탭 줄 왼쪽 신호등 |
| Edge, VS Code, 터미널, 메모장, 계산기, 설정처럼 제목 표시줄을 직접 그리는 앱 | 원래 단추가 있던 오른쪽 자리에 신호등 |
| 게임, 안티치트·보안 프로그램, 관리자 권한으로 실행한 앱, 32비트 앱 | 바꾸지 않음 |

다른 앱에 DLL을 넣는 방식이라 다음 규칙을 지킵니다.

- 안티치트가 있는 게임을 실행하는 동안에는 새 창에 넣지 않습니다. 이미 붙은 앱은 그대로 둡니다. 탐지를 피하는 기능은 없으며 앞으로도 만들지 않습니다.
- 직접 확인한 Windows 빌드에서만 켜집니다. 다른 빌드에서는 신호등, 파일 탐색기 꾸미기, 시스템 아이콘만 꺼지고 나머지는 그대로 동작합니다.
- **설정 > 윈도우**에서 기능을 끄거나 앱을 제외할 수 있습니다. 끄면 열려 있는 창도 바로 원래 모습으로 돌아옵니다.

### Windows 키

Windows 키만 눌렀다 떼면 Launchpad가 열리고, `Win + E` 같은 조합은 그대로 동작합니다. 이를 알아보려고 키보드 신호를 살펴보지만, 어떤 키를 눌렀는지 저장하거나 보내지 않습니다. 전체 화면 앱을 쓰는 동안이나 관리자 권한으로 실행한 창이 앞에 있을 때는 시작 메뉴가 열립니다. **설정 > Dock**에서 끌 수 있습니다.

## 설치

Windows 11 24H2 이상, x64 PC가 필요합니다.

1. [Releases](https://github.com/milkchan128/macos-theme-for-windows/releases/latest)에서 `macos-theme-for-windows-setup.exe`를 받아 실행합니다.
2. **설치**를 누르고 관리자 권한을 허용합니다.
3. 글꼴까지 적용하려면 다시 시작합니다. 로그인하면 테마가 자동으로 켜지고 설정 화면이 열립니다.

설치 전에 알아 두세요.

- **서명되지 않은 프로그램입니다.** SmartScreen 경고가 뜨면 **추가 정보 > 실행**을 누르세요. 관리자 권한 창에는 게시자가 "알 수 없음"으로 나옵니다.
- **스마트 앱 컨트롤이 켜진 PC에서는 실행되지 않습니다.** 설치 프로그램이 이 보안 기능을 대신 끄지 않습니다.
- 메뉴 막대의 시계는 PC의 시간대와 관계없이 한국 시간으로 표시됩니다.
- 아이콘을 바꾸면 이미 열려 있던 폴더 창의 큰 아이콘은 창을 닫았다 열어야 바뀝니다. macOS처럼 폴더에 내용물을 비춰 보이지 않으며, 테마를 끄면 Windows의 폴더 미리 보기가 돌아옵니다.

## 문제가 생기면

- `Ctrl + Alt + Shift + F12`를 누르면 기본 작업 표시줄과 창 단추가 바로 돌아옵니다. 다시 누르면 테마가 켜집니다.
- 특정 앱의 창이 이상하면 **설정 > 윈도우**에서 그 앱을 제외해 주세요.
- 테마가 2분 안에 세 번 멈추면 스스로 꺼지고, 다음 로그인 때도 꺼진 상태로 시작합니다. 시작 메뉴의 **macOS Theme**에서 다시 켤 수 있습니다.
- 로그는 `%LOCALAPPDATA%\macos-theme-for-windows\app.log`에 있습니다.

**설정 > 앱 > 설치된 앱**에서 제거하면 작업 표시줄, 창 단추, 아이콘, 배경화면, 글꼴이 설치하기 전으로 돌아갑니다. 글꼴은 다시 시작한 뒤에 돌아옵니다.

## 직접 빌드하기

Rust(stable)와 Visual Studio Build Tools(C++ 워크로드)가 필요합니다.

```powershell
cargo test --workspace
cargo build --release -p app
cargo build --profile dll -p frame   # 제목 표시줄 DLL
python tools\icons.py   # 아이콘을 다시 만들 때만 (pillow, resvg_py 필요)
cargo xtask pack        # dist에 설치 파일을 만듭니다
```

화면은 Hyper-V VM에서 확인합니다. `tools\vm\create.ps1`로 VM을 만들고 `tools\vm\run.ps1 -Name <VM> -Step tools\sandbox\s13.ps1 -Exe <실행 파일>, <DLL>`로 시험 단계를 돌립니다.

## 라이선스

프로그램은 [MIT](LICENSE)입니다. 시스템 아이콘과 Dock 앱 아이콘(`assets/icons`, `assets/icons-src`)은 [GPL-3.0](assets/icons-src/COPYING)이며, 함께 배포하는 오픈 소스는 [THIRD-PARTY.md](THIRD-PARTY.md)에 있습니다.

---

## English

**Unofficial.** Not affiliated with Apple Inc. or Microsoft, and it contains none of their fonts, icons or wallpapers.

It replaces the Windows taskbar with a Dock and a menu bar, opens a searchable Launchpad with the Windows key, adds Control Center and Notification Center, puts traffic-light buttons on app windows, restyles File Explorer, swaps system icons for the macOS-style [MacTahoe](https://github.com/vinceliuice/MacTahoe-icon-theme) set (or a 7TSP pack you import), and applies a matching system font and wallpaper. It comes with its own settings app and signed automatic updates.

The traffic lights work by loading a small DLL into ordinary apps. Games, anti-cheat and security software, elevated apps and 32-bit apps are left alone, and nothing new is injected while an anti-cheat game is running. This feature only turns on for Windows builds that have been checked. You can turn it off or exclude apps in **Settings > Windows**.

The Windows key opens Launchpad only when pressed on its own, so shortcuts such as `Win + E` keep working, and `Ctrl + Esc` opens the Start menu. The app watches the keyboard to tell these apart but never stores or sends what you type. Full-screen apps and windows running as administrator still get the Start menu. You can turn this off in **Settings > Dock**.

**Requirements:** Windows 11 version 24H2 or later, x64.

**Install:** download `macos-theme-for-windows-setup.exe` from [Releases](https://github.com/milkchan128/macos-theme-for-windows/releases/latest), run it and restart when asked.

- The app is not code-signed. If SmartScreen appears, choose **More info > Run anyway**.
- It will not run while Smart App Control is on, and the installer never turns that feature off for you.
- The menu bar clock always shows Korean time, whatever time zone your PC uses.

**If something goes wrong:** press `Ctrl + Alt + Shift + F12` to get the standard taskbar and window buttons back. Uninstalling from **Settings > Apps** restores your taskbar, window buttons, icons, wallpaper and fonts.
