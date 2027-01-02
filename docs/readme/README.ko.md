<!-- source: sha256:c39565116053 -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">마우스 포인터 위치에 열리는 Windows, macOS, Linux용 원형 메뉴: 앱을 열고, 명령을 실행하고, 선택한 텍스트를 다루고, 파일을 변환합니다.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="최신 릴리스"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="전체 다운로드 수"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="라이선스"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational" alt="지원 플랫폼: Windows, macOS, Linux">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="웹사이트"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">AI의 도움으로 번역되었습니다. <a href="../../README.md">영어 README</a>가 가장 최신입니다.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Whirl 휠: 앱, 폴더, 명령어 등을 놓는 1~10개의 항목이 원을 가득 채웁니다."></p>

## Whirl을 쓰는 이유

자주 쓰는 것은 포인터가 어디에 있든 키 한 번과 동작 한 번이면 됩니다. **Alt+Q**(Mac에서는 **Option+Q**)를 누른 채 가리키고 놓으세요. 끌고 있는 파일은 같은 휠에서, 내 컴퓨터에서 다른 형식으로 바꿀 수 있습니다.

## 기능

- 앱, 파일, 폴더, 웹사이트를 열고, 명령을 실행하고, 단축키를 보냅니다.
- 휠에는 1~10개의 항목이 있으며 원 전체를 채웁니다. 항목 하나는 최대 10개를 열 수 있고, 그 각각은 셋째 단계에서 최대 5개를 가질 수 있습니다.
- 숫자 1~9와 0으로 열 자리를 고릅니다.
- 내장 변환기: 파일을 형식 위로 끌어다 놓습니다.
- 선택한 텍스트용 휠이 따로 있고, 고른 앱마다 휠을 둘 수 있습니다.
- 세 가지 선 굵기의 아이콘, 직접 만든 아이콘, 웹사이트의 아이콘. Windows와 macOS에서는 앱의 아이콘도 씁니다.
- 휠 자체가 편집기인 설정 창, 그리고 글꼴·크기·아이콘 굵기를 정하는 **Look**(모양) 그룹.

<details>
<summary><b>기능 더 보기</b></summary>

- 마우스나 키보드로 사용합니다. 입력하면 검색합니다.
- 일상용 휠은 최대 8개로 Page Up과 Page Down으로 바꾸며, 앱별 휠은 최대 32개입니다. Windows에는 VS Code용 휠이 들어 있습니다.
- Restart(다시 시작)처럼 되돌리기 어려운 동작은 누르고 있는 동안에만 실행됩니다.
- 직접 만든 아이콘은 SVG 파일, 붙여넣은 SVG 코드, 그림에서 가져올 수 있습니다.
- Rust로 작성했습니다. 휠을 직접 그리므로 웹 엔진이 없습니다.

</details>

<p align="center"><img src="../../assets/editor.png" width="720" alt="Windows 설정 창: 휠 자체가 편집기입니다."></p>

<p align="center"><img src="../../assets/look.png" width="390" alt="Windows의 Look 그룹: 글꼴, 글자 크기, 휠 크기, 아이콘 크기와 굵기, 휠 미리보기."> <img src="../../assets/converter.png" width="390" alt="JPG 그림의 변환기 휠과 바꿀 수 있는 형식."></p>

GitHub의 Windows 머신에서 commit `4739d12`로 측정: 설치 파일 8.5 MB(8,468,848바이트), 설치 후 30.3 MB(30,301,409바이트), 유휴 시 전용 메모리 5.1 MB, 휠은 17.6 ms에 열립니다(11회 중앙값, 시작 후 첫 번째는 85.5 ms). 사용자 PC에서는 다를 수 있습니다. macOS와 Linux의 수치는 없습니다.

## 설치

macOS와 Linux 버전은 자동 테스트로만 확인했으며, 실제 컴퓨터에서 사람이 확인하지 않았습니다. 세 시스템 모두 설정 창이 같으며, 휠 자체가 편집기입니다.

### Windows

Whirl은 64비트 Windows 10(버전 1607 이상) 또는 Windows 11이 필요합니다.

1. [릴리스 페이지](https://github.com/akshit-bansal11/whirl/releases/latest)에서 `Whirl-<version>-x64-setup.exe`를 받으세요.
2. 실행하세요. 설치 파일에 코드 서명이 되어 있지 않아 Windows에서 **Windows의 PC 보호** 창이 뜰 수 있습니다. 이는 Windows가 게시자를 알지 못한다는 뜻입니다. 파일을 신뢰한다면 **추가 정보**를 선택한 다음 **실행**을 선택하세요.

현재 사용자 전용으로 설치되며 관리자 권한을 요청하지 않습니다. 설치가 끝나면 시계 옆 트레이에 자리 잡습니다. 아이콘을 클릭하면 휠이 열리고, 마우스 오른쪽 버튼으로 클릭하면 메뉴가 열립니다. 이전 버전의 Whirl이 실행 중이라면 설치하기 전에 해당 메뉴에서 종료하세요.

먼저 파일을 확인하려면 같은 릴리스의 `SHA256SUMS`에 있는 줄과 파일의 지문을 비교하세요:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

[GitHub CLI](https://cli.github.com)로 이 파일이 이 저장소에서 빌드되었는지도 확인할 수 있습니다:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

### macOS

Apple silicon 또는 Intel의 macOS 11 이상이 필요합니다. [릴리스 페이지](https://github.com/akshit-bansal11/whirl/releases/latest)에서 `Whirl-<version>-macos-universal.dmg`를 받아 **Whirl**을 **응용 프로그램**으로 끌어다 놓으세요.

Whirl은 Apple의 공증을 받지 않아 macOS가 바로 열지 않습니다. 파일을 신뢰한다면:

1. Whirl을 열어 보고 경고를 닫습니다. Whirl을 휴지통으로 옮기지 마세요.
2. **시스템 설정**을 열고 **개인정보 보호 및 보안**을 엽니다.
3. 아래로 스크롤해 **그래도 열기**를 클릭한 다음 **열기**를 클릭합니다.

자세한 내용: [macOS에 Whirl 설치](../INSTALL-MACOS.md).

### Linux

x64와 arm64용 `.deb`, `.rpm`, `.tar.gz` 파일이 있습니다. Whirl은 X11과, KDE Plasma·GNOME·sway의 Wayland에서 실행되며, Wayland에서는 아직 안 되는 동작이 있습니다. [Linux에 Whirl 설치](../INSTALL-LINUX.md)를 보세요.

## 빠른 시작

1. **Alt+Q**를 누른 채로 있으세요. 포인터 위치에서 휠이 열립니다.
2. 항목을 가리키거나, 화살표 키를 쓰거나, 번호를 누릅니다(1~9, 열 번째는 0).
3. 놓으면 선택됩니다. 클릭이나 **Enter**도 됩니다. 하위 메뉴가 있는 항목은 두 번째 고리를 엽니다.
4. 가운데에서 손을 떼거나 **Escape**를 눌러 휠을 닫으세요.
5. 텍스트를 선택하고 **Alt+Q**를 다시 누른 채로 있어 보세요. 그 텍스트 전용 휠이 열립니다.

이것이 **Quick** 모드입니다. 설정의 **How to pick**에서 고르는 **Manual** 모드에서는 **Alt+Q**를 한 번 누른 다음 클릭합니다.

모든 키는 [사용자 가이드](../USER-GUIDE.md#keys)에 있습니다.

## 드래그해서 변환

1. 파일 관리자에서 파일을 하나 이상 끌기 시작합니다. 마우스 단추를 누르고 있으세요.
2. **Alt+Q**를 누르세요. 이 파일들을 바꿀 수 있는 형식들이 휠에 나타납니다.
3. 마우스 단추를 놓고 형식을 고릅니다. Mac과 Wayland를 쓰는 Linux에서는 휠이 파일을 알아보도록 먼저 포인터를 조금 움직이세요.

새 파일은 원본 옆에 저장됩니다. 원본은 바뀌지 않으며, 아무것도 덮어쓰지 않습니다. 이미지, PDF, 동영상, 오디오, 자막, 문서, 스프레드시트, 데이터, 압축 파일, 전자책, 글꼴, 3D 모델, 지도, 연락처, 도면을 지원합니다. [전체 형식 목록](../USER-GUIDE.md#what-it-converts)과 제한 사항은 사용자 가이드에 있습니다.

## 이미지 업스케일

Windows, macOS, x64 Linux 전용. PC에서 실행되는 AI 모델로 그림의 가로와 세로를 2, 4, 8, 16배로 키웁니다. 설정의 **Add-ons**(추가 기능) 페이지에서 모델을 내려받은 다음, 변환기 휠의 **Edit**(편집) 페이지에서 **Upscale**(확대)을 고르세요. Vulkan을 지원하는 그래픽 카드가 필요하며 결과는 최대 268메가픽셀입니다.

## 링크에서 다운로드

링크를 끌고 **Alt+Q**를 누르면 휠이 받습니다. 링크에 있는 화질로 영상을 MP4, WEBM, MKV로, 소리만 MP3, M4A, Opus로, 또는 자막을 저장합니다. 설정의 **Add-ons** 페이지에서 내려받는 yt-dlp를 사용합니다. 내려받을 권리가 있는 것만 받으세요. 많은 사이트가 약관에서 금지합니다.

## 설정

트레이 아이콘(Mac에서는 메뉴 막대 아이콘)의 메뉴를 열고 **Settings**(설정)를 고릅니다. App, Website, Submenu(하위 메뉴) 같은 타일을 휠로 끌거나 **Add item**(항목 추가)을 누릅니다. 항목을 끌어 옮기고, **Bin**(휴지통)에 놓아 없앱니다. 파일, 프로그램, 웹 링크도 휠에 놓을 수 있습니다. **General** 페이지의 **Look**에서 글꼴, 글자 크기, 휠 크기, 아이콘 크기와 굵기를 정합니다. 단축키를 바꾸고, **Start with Windows**(Windows와 함께 시작, macOS와 Linux에서는 **Start at login**)를 켜고, 변환한 파일의 저장 방식을 정할 수도 있습니다. 변경 사항은 저절로 저장되며 **Undo**(실행 취소)로 휠의 변경을 하나씩 되돌립니다.

Windows에서 처음 실행하면 휠의 앱 가운데 표준 아이콘이나 단순한 원이 있는 항목에 앱 아이콘이 붙습니다. 직접 고른 아이콘은 바꾸지 않습니다.

## 문서

- [사용자 가이드](../USER-GUIDE.md): 할 수 있는 모든 것.
- [아키텍처](../ARCHITECTURE.md): Whirl이 만들어진 방식.
- [개발](../DEVELOPING.md): 빌드, 테스트, 릴리스.
- [변경 기록](../../CHANGELOG.md): 버전별 변경 사항.

## 보안 및 개인정보 보호

- 계정 없음, 추적 없음. Whirl은 스스로 업데이트하지 않으며, 다운로드 도구에는 **Update**(업데이트) 버튼이 있습니다.
- 파일은 내 컴퓨터에서 변환됩니다. 업로드되지 않습니다.
- Whirl이 스스로 온라인에 접속하는 경우는 하나뿐입니다. 휠에 올린 웹사이트의 아이콘을 그 사이트에서 가져옵니다. 설정에서 끌 수 있습니다.
- 추가 기능은 **Download**(다운로드) 또는 **Update** 버튼을 누를 때만 가져옵니다. 링크는 휠이 받은 뒤에만 조회합니다.
- 선택한 텍스트에서 **Search**(검색)를 누르면 브라우저에서 해당 텍스트로 Google 검색이 열립니다.
- `config.json`에는 선택했을 때 실행되는 명령어가 들어 있습니다. 신뢰할 수 없는 사람이 만든 파일은 사용하지 마세요.

자세한 내용과 문제 신고 방법은 [SECURITY.md](../../SECURITY.md)에 있습니다.

## 제거

macOS와 Linux는 위의 설치 페이지를 보세요. Windows에서는:

1. 트레이 아이콘을 마우스 오른쪽 버튼으로 클릭하고 **Quit**(종료)을 선택하세요.
2. Windows **설정**을 열고 **앱**, **설치된 앱**으로 차례로 이동하세요.
3. **Whirl**을 찾아 **제거**를 선택하세요.

설정은 그대로 남습니다. 설정까지 지우려면 `%APPDATA%\Whirl` 폴더를 삭제하세요.

## 기여하기

- 버그나 Whirl에 바라는 점: [이슈 열기](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- 보안 문제: [SECURITY.md](../../SECURITY.md)에 따라 비공개로 신고해 주세요.
- 코드: [CONTRIBUTING.md](../../CONTRIBUTING.md)를 읽어 주세요. 모든 참여자는 [행동 강령](../../CODE_OF_CONDUCT.md)을 따릅니다.

## 후원

Whirl은 무료입니다. 유용하게 쓰셨고 금전적으로 마음을 전하고 싶다면 세 가지 방법이 있습니다.

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**: 어디서든 가능.
- **[PayPal](https://paypal.me/AkshitBansal141)**: 어디서든 가능.
- **UPI**: 인도의 모든 UPI 앱에서: `artistbansal2004@okaxis`

스타, 버그 제보, 주변에 알려 주시는 것도 그만큼 큰 도움이 됩니다.

## 라이선스

[MIT](../../LICENSE).

## 크레딧

- 아이콘은 프로젝트 자체 아이콘 라이브러리에서 왔으며 MIT 라이선스입니다.
- 웹사이트 글꼴은 SIL Open Font License 1.1에 따라 제공되는 [Geist 및 Geist Mono](https://github.com/vercel/geist-font) 입니다 ([전문](../../site/fonts/LICENSE-Geist.txt)).
- 변환기는 수정하지 않은 [FFmpeg](https://ffmpeg.org)를 GNU Lesser General Public License 버전 2.1 이상에 따라 사용합니다. 소스는 [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz)에 있으며, 각 릴리스에는 `Whirl-<version>-media-sources.zip`으로 소스가 함께 제공됩니다.
- FFmpeg에는 다른 라이브러리가 함께 있으며 각각의 라이선스를 따릅니다.
- 추가 기능은 설치 파일에 포함되어 있지 않으며 설정에서 다운로드합니다. yt-dlp(GPL-3.0-or-later), QuickJS-NG(MIT), Real-ESRGAN-ncnn-vulkan(MIT), Real-ESRGAN 모델(BSD-3-Clause), Philip Hofmann의 4xHFA2k(CC BY 4.0, ncnn으로 변환)입니다.
- Linux에서는 H.264 영상을 Cisco의 OpenH264 라이브러리로 만듭니다. **Add-ons** 페이지에서 내려받는 추가 기능입니다. OpenH264 Video Codec provided by Cisco Systems, Inc. BSD 라이선스를 따르며, 개인적이고 대가를 받지 않는 사용에는 Cisco의 H.264 특허 라이선스가 적용됩니다.
- 다른 모든 라이선스는 Whirl과 함께 설치되는 `THIRD-PARTY-NOTICES.txt`에 있습니다. 트레이 메뉴의 **Licences**(라이선스) 항목을 누르면 열립니다.
- Whirl은 Kando와 Arc에서 영감을 받았습니다. 두 프로젝트, Microsoft, Apple과 관련이 없으며 이들의 보증을 받지 않았습니다. Windows는 Microsoft, macOS는 Apple, Linux는 Linus Torvalds의 상표입니다.
