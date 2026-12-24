# 함께 배포하는 오픈 소스

macos-theme-for-windows에 들어 있는 다른 사람의 저작물과 라이선스입니다.
This file lists third-party works included in macos-theme-for-windows.

## 글꼴 / Font

- Pretendard: Copyright (c) 2021, Kil Hyung-jin. SIL Open Font License 1.1
  https://github.com/orioncactus/pretendard
  라이선스 전문은 `fonts/OFL.txt`에 있습니다.
  시스템 글꼴 적용을 켜면 사용자의 PC 안에서만 이름을 바꾼 묶음을 만들며, 그 묶음은 배포하지 않습니다.

## 시스템 아이콘과 Dock 앱 아이콘 / System and Dock icons

- MacTahoe icon theme: Vince Liuice. GNU General Public License v3.0
  https://github.com/vinceliuice/MacTahoe-icon-theme
  `icons` 폴더의 그림은 이 테마의 SVG를 Windows 아이콘과 PNG로 바꾸고, 일부에 무늬와 배지를 겹쳐 그리거나 같은 모양으로 새로 그린 것입니다. 이 그림들도 GPL-3.0입니다.
  앱 아이콘에 나오는 로고는 각 회사의 상표이며, 이 프로젝트는 그 회사들과 관련이 없습니다.
  라이선스 전문은 `icons/COPYING`에 있고, 쓴 SVG 원본과 변환 스크립트는 저장소의 `assets/icons-src`와 `tools/icons.py`에 있습니다.
  The icons are separate data files and are licensed under the GPL-3.0. Their source SVGs and the conversion script are in the repository.
  https://github.com/milkchan128/macos-theme-for-windows/tree/main/assets/icons-src
- 메뉴 막대의 Apple 로고 도형: Simple Icons, CC0 1.0. 로고 자체는 Apple Inc.의 상표입니다.
  https://github.com/simple-icons/simple-icons

Apple과 Microsoft의 글꼴, 아이콘, 배경화면은 들어 있지 않습니다.

## Rust 라이브러리 / Rust libraries

| 이름 | 라이선스 | 주소 |
|---|---|---|
| itoa v1.0.19 | MIT OR Apache-2.0 | https://github.com/dtolnay/itoa |
| memchr v2.8.4 | Unlicense OR MIT | https://github.com/BurntSushi/memchr |
| serde v1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_core v1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_json v1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| windows v0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-collections v0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-core v0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-future v0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-link v0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-numerics v0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-reference v0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-result v0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-strings v0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-threading v0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-time v0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| zmij v1.0.23 | MIT | https://github.com/dtolnay/zmij |

`MIT OR Apache-2.0`로 표시된 라이브러리는 MIT 라이선스를 선택해 사용합니다.

### MIT License

- itoa, serde, serde_core, serde_json, zmij: Copyright (c) David Tolnay, Erick Tryzelaar
- memchr: Copyright (c) 2015 Andrew Gallant
- windows, windows-*: Copyright (c) Microsoft Corporation

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
