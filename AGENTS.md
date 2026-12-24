# AGENTS.md

프로젝트 규칙은 [CLAUDE.md](CLAUDE.md)를 따른다.

## Development Map

### Structure
crates/
├─ kit/src/            # 화면·설정·배포 공통부
│  ├─ gfx, glass, motion, window, text, theme, icons  # 합성 렌더링, Liquid Glass, 디자인 토큰
│  ├─ config, i18n, paths, reg   # 설정 파일, 문구·KST, 폴더, 레지스트리
│  ├─ fontpack.rs      # 시스템 이름을 가진 글꼴 묶음 생성
│  └─ archive, sign, http   # 설치 묶음, 서명, 내려받기
├─ app/src/            # macos-theme.exe 하나로 모든 역할
│  ├─ main.rs          # 실행 인자별 역할 분기
│  ├─ watchdog.rs      # 셸 감시, 긴급 해제, 업데이트 시점
│  ├─ shell.rs         # 창 이벤트 → Dock·메뉴 막대 갱신
│  ├─ dock, menubar, menu, tray, status, taskbar   # 셸 화면 요소
│  ├─ look.rs, fan.rs  # Dock 기본 배치·앱별 그림, 다운로드 스택
│  ├─ launchpad.rs, winkey.rs   # 앱 목록 화면·검색, Windows 키 감지
│  ├─ panel.rs, system.rs     # 제어·알림 센터 화면, 시스템 값 읽고 쓰기
│  ├─ banner.rs, monitor.rs   # 알림 배너 위치, 모니터·배경화면 밝기와 흐린 조각
│  ├─ preview.rs       # 디버그 빌드 전용 `--preview` 화면 미리보기
│  ├─ frames.rs, policy.rs    # DLL을 넣을 창 고르기, 제외 규칙·확인한 빌드
│  ├─ icons.rs         # 아이콘팩 고르기, 7TSP 팩 불러오기, 저장된 아이콘
│  ├─ ui, settings, setup     # 위젯, 설정 앱, 설치·제거 화면
│  ├─ install.rs, fonts.rs    # 관리자 권한 작업
│  └─ update.rs, state.rs     # 업데이트, 원래 상태 기록
├─ frame/src/          # 다른 앱 안에서 도는 DLL (panic=unwind)
│  ├─ lib.rs, draw.rs, inside.rs   # 신호등 띠: Full·Cover·Tabs 방식, 창 안에 붙이기
│  ├─ icons.rs         # 탐색기의 아이콘 추출 호출을 팩으로 돌리기
│  └─ xaml.rs, rules.rs       # 탐색기 XAML 속성 바꾸기·되돌리기
└─ xtask/              # 서명 키, 아이콘, 설치 파일 만들기
assets/                # 글꼴, 배경화면, 공개 키, icons(만든 결과, dock은 앱 그림)·icons-src(GPL 원본)
tools/icons.py         # icons-src → icons 변환
tools/sandbox/, tools/vm/     # 화면 시험 단계(s1~s24), Hyper-V VM에서 실행
docs/releases/         # 태그별 릴리스 글

### Flow
- 실행: 로그인 예약 작업 → `--autostart`(감시) → `--shell`
- 설정: `--settings` → config.json → WM_RELOAD → 셸
- 설치: setup.exe → 설치 화면 → UAC → `--install-machine` → 재부팅 → 자동 시작
- 업데이트: `--check-update` → 서명 확인 → `--finish-update` → 관리자 예약 작업 `--apply-update`
- 신호등: 창 이벤트 → policy → 그 스레드에만 훅 → DLL이 창에 붙음 → WM_FRAME 응답 → 훅 해제
- Launchpad: winkey 훅·Dock 칸 → WM_LAUNCHPAD → 셸 → launchpad
- 아이콘: 셸 → 탐색기 창마다 DLL → 보조 프로세스 `--store-icons`가 저장 파일 채움 → 탐색기마다 새로 그림
- 배포: `v*` 태그 → GitHub Actions → `cargo xtask pack` → Releases

### Dependencies
- windows: Win32·WinRT 전체 (렌더링, 암호, 압축, HTTP 포함)
- serde, serde_json: 설정과 업데이트 정보 / winresource: 빌드 때 아이콘·버전 정보

### Decisions & Constraints
- 움직임은 Composition이 맡고, 유휴 상태에서 타이머로 다시 그리지 않는다
- 일반 권한 프로세스가 만든 파일은 서명 확인 없이 관리자 쪽에서 쓰지 않는다
- 관리자 작업의 상태와 로그는 Program Files 아래 `state`에만 둔다
- 레지스트리를 바꾸기 전에 원래 값을 백업하고, 제거 때 그 값 그대로 되돌린다
- 가짜 트레이가 받은 메시지는 온 방식(post/send) 그대로 탐색기에 넘긴다. 섞으면 탐색기가 죽는다 (s22)
- 앱 바 등록 중에는 가짜 트레이 창을 뒤로, 그 밖에는 항상 앞에 둔다
- 오래 걸리는 일은 화면 스레드에서 하지 않는다
- 그리는 데 쓰는 글꼴 파일은 화면이 떠 있는 동안 지우지 않는다
- `assets/update-key.pub`을 바꾸면 기존 사용자가 업데이트를 받지 못한다
- PC를 끌 때 셸이 끝난 것은 고장으로 세지 않는다 (watchdog::session_ending)
- 버전을 올릴 때 Cargo.toml, 태그, docs/releases 글을 함께 맞춘다
- Apple·Microsoft 원본 글꼴·아이콘·배경화면과 7TSP 팩을 저장소와 설치 파일에 넣지 않는다
- 확인하지 않은 Windows 빌드에서는 DLL을 넣지 않는다 (policy::VERIFIED)
- DLL은 내용 해시가 든 이름으로 싣는다. 같은 이름으로 내용을 바꾸면 탐색기가 죽는다
- DLL이 등록한 창 클래스는 DLL이 내려가도 남는다. 붙을 때 먼저 지우지 않으면 업데이트 뒤 앱이 죽는다 (s18)
- 메뉴 막대의 `theme`은 배경화면 밝기에 맞춘 색이다. 메뉴·패널에는 `base`를 넘긴다
- 신호등은 창과 함께 움직여야 한다: Cover는 창 안 합성 그림, Tabs는 자식 창, Full은 창과 묶어 옮기기 (s23)
- 다른 앱의 창 스타일·배치는 바꾸지 않고, 바꾼 XAML 속성은 원래 값을 보관한다
- 아이콘은 메모리에서만 바꾼다. 시스템 파일과 레지스트리 아이콘 값은 건드리지 않는다
- Apple 로고는 메뉴 막대에만 쓴다. 제품 로고는 `Icon::Logo`다
- Composition에 가우시안 흐림 효과를 넣으면 wuceffects.dll이 죽는다 (26100)
- 키보드 훅은 Windows 키를 혼자 눌렀는지와 한/영 키만 본다. 입력을 저장하거나 기록하지 않는다
- 키보드 원시 입력을 등록하면 우리 창이 앞일 때 훅이 불리지 않는다. 둘을 함께 쓰지 않는다
- 사용자가 바꾼 Dock 배치는 업데이트로 덮어쓰지 않는다
- 안티치트 우회 기능을 만들지 않는다
