<p align="center"><img src="assets/logo.png" width="96" alt=""></p>
<h1 align="center">macos-theme-for-windows</h1>
<p align="center">Windows 11을 macOS Golden Gate 스타일로 바꾸는 가벼운 테마<br>A lightweight macOS Golden Gate look for Windows 11</p>

![Dock, 메뉴 막대, 설정 화면](docs/desktop.png)

> **비공식 프로젝트입니다.** Apple Inc., Microsoft와 관련이 없으며 두 회사의 글꼴, 아이콘, 배경화면을 포함하지 않습니다. macOS와 Golden Gate는 Apple Inc.의, Windows는 Microsoft의 상표입니다.

[English](#english)

## 무엇이 바뀌나요

- **Dock**: 기본 작업 표시줄을 대신합니다. 확대 효과, 드래그로 순서 바꾸기, 앱 고정, 자동 숨기기를 지원하고 모든 앱 아이콘을 같은 모양의 판 위에 올립니다.
- **메뉴 막대**: 시계, 소리, 네트워크, 배터리, 한/영 상태와 다른 앱의 트레이 아이콘을 보여 줍니다. 전체 화면 앱에서는 Dock과 함께 사라집니다.
- **글꼴**: PC에 Apple SD Gothic Neo가 설치되어 있으면 그 글꼴을, 없으면 Pretendard를 Windows 전체에 적용합니다.
- **설정 앱**: 라이트/다크, 강조 색상, Liquid Glass 투명도, 배경화면, Dock과 메뉴 막대를 바꿉니다.
- **자동 업데이트**: 하루에 한 번 확인하고, 서명이 맞는 파일만 다음 로그인 때 설치합니다. 새 버전이 계속 실패하면 이전 버전으로 돌아갑니다.

제목 표시줄, 파일 탐색기, 알림 센터는 다음 버전에서 차례로 추가됩니다.

## 설치

Windows 11 24H2 이상, x64 PC가 필요합니다.

1. [Releases](https://github.com/milkchan128/macos-theme-for-windows/releases/latest)에서 `macos-theme-for-windows-setup.exe`를 받아 실행합니다.
2. **설치**를 누르고 관리자 권한을 허용합니다.
3. 글꼴까지 적용하려면 다시 시작합니다. 로그인하면 테마가 자동으로 켜지고 설정 화면이 열립니다.

설치 전에 알아 두세요.

- **서명되지 않은 프로그램입니다.** SmartScreen 경고가 뜨면 **추가 정보 > 실행**을 누르세요. 관리자 권한 창에는 게시자가 "알 수 없음"으로 나옵니다.
- **스마트 앱 컨트롤이 켜진 PC에서는 실행되지 않습니다.** 설치 프로그램이 이 보안 기능을 대신 끄지 않습니다.
- 메뉴 막대의 시계는 PC의 시간대와 관계없이 한국 시간으로 표시됩니다.

## 문제가 생기면

- `Ctrl + Alt + Shift + F12`를 누르면 기본 작업 표시줄이 바로 돌아옵니다. 다시 누르면 테마가 켜집니다.
- 테마가 2분 안에 세 번 멈추면 스스로 꺼지고, 다음 로그인 때도 꺼진 상태로 시작합니다. 시작 메뉴의 **macOS Theme**에서 다시 켤 수 있습니다.
- 로그는 `%LOCALAPPDATA%\macos-theme-for-windows\app.log`에 있습니다.

**설정 > 앱 > 설치된 앱**에서 제거하면 작업 표시줄, 배경화면, 글꼴이 설치하기 전으로 돌아갑니다. 글꼴은 다시 시작한 뒤에 돌아옵니다.

## 직접 빌드하기

Rust(stable)와 Visual Studio Build Tools(C++ 워크로드)가 필요합니다.

```powershell
cargo test --workspace
cargo build --release -p app
cargo build --profile dll -p frame   # 제목 표시줄 DLL
cargo xtask pack        # dist에 설치 파일을 만듭니다
```

Windows Sandbox에서 화면을 확인하려면 `tools\sandbox\run.ps1 -Step tools\sandbox\s1.ps1`을 실행합니다.

## 라이선스

[MIT](LICENSE). 함께 배포하는 오픈 소스는 [THIRD-PARTY.md](THIRD-PARTY.md)에 있습니다.

---

## English

**Unofficial.** Not affiliated with Apple Inc. or Microsoft, and it contains none of their fonts, icons or wallpapers.

It replaces the Windows taskbar with a Dock and a menu bar, applies a matching system font and wallpaper, and comes with its own settings app and signed automatic updates. Title bars, File Explorer and Notification Center will follow in later versions.

**Requirements:** Windows 11 version 24H2 or later, x64.

**Install:** download `macos-theme-for-windows-setup.exe` from [Releases](https://github.com/milkchan128/macos-theme-for-windows/releases/latest), run it and restart when asked.

- The app is not code-signed. If SmartScreen appears, choose **More info > Run anyway**.
- It will not run while Smart App Control is on, and the installer never turns that feature off for you.
- The menu bar clock always shows Korean time, whatever time zone your PC uses.

**If something goes wrong:** press `Ctrl + Alt + Shift + F12` to get the standard taskbar back. Uninstalling from **Settings > Apps** restores your taskbar, wallpaper and fonts.
