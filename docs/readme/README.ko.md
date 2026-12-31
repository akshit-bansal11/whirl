<!-- source: sha256:c6927e65d5cf -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">마우스 포인터 위치에서 열리는 Windows용 원형 메뉴. 앱을 열고, 명령어를 실행하고, 선택한 텍스트를 다루고, 파일을 변환할 수 있습니다.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="최신 릴리스"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="전체 다운로드 수"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="라이선스"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="플랫폼: Windows 10 및 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="웹사이트"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">AI의 도움으로 번역되었습니다. <a href="../../README.md">영어 README</a>가 가장 최신입니다.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Whirl 휠: 앱, 폴더, 명령어 등을 놓는 1~10개의 항목이 원을 가득 채웁니다."></p>

## Whirl을 쓰는 이유

자주 쓰는 것들이 포인터가 어디에 있든 키 한 번과 손짓 한 번 거리에 있습니다. **Alt+Q**를 누른 채 가리키고 손을 떼세요. 드래그 중인 파일도 내 PC에서 바로 이 휠 위에서 다른 형식으로 바꿀 수 있습니다.

## 기능

- 앱, 파일, 폴더, 웹사이트를 열고, 명령어를 실행하고, 단축키를 누릅니다.
- 하위 메뉴: 한 항목에 최대 10개를 더 담을 수 있고, 그 각 항목에는 세 번째 단계로 최대 5개를 담을 수 있습니다.
- 선택한 텍스트 전용 휠과, 지정한 앱마다 따로 쓰는 휠.
- 내장 변환기: 파일을 원하는 형식 위로 드래그하세요.
- 나만의 아이콘. 앱은 자체 아이콘을, 웹사이트는 해당 사이트의 아이콘을 보여 줍니다.
- 휠 자체가 편집기인 설정 창.

<details>
<summary><b>더 자세한 기능</b></summary>

- 마우스나 키보드로 사용할 수 있습니다. 입력해서 검색하세요.
- 일상용 휠을 최대 8개까지 만들어 Page Up과 Page Down으로 전환할 수 있고, 단일 앱용 휠은 최대 32개까지 만들 수 있습니다. VS Code용 휠이 기본으로 들어 있습니다.
- '다시 시작'처럼 되돌리기 어려운 동작은 누르고 있는 동안에만 실행됩니다.
- Windows 대비 테마를 따릅니다.
- 기본 아이콘 세트 외에 143개의 아이콘을 더 고를 수 있습니다.
- SVG 파일, 붙여넣은 SVG 코드, 또는 이미지로 나만의 아이콘을 만들 수 있습니다.
- Rust로 작성되었습니다. Windows 자체 기능으로 직접 그려서 내부에 웹 엔진이 없습니다.

</details>

커밋 `02d6440`에서 GitHub의 Windows 머신으로 측정: 설치 파일 8.3 MB(8,330,304바이트), 설치 후 29.8 MB(29,846,424바이트), 대기 시 전용 메모리 5.2 MB, 휠이 열리는 시간 22.8 ms(중앙값) 및 24.2 ms(95%). 사용 중인 PC에 따라 다를 수 있습니다.

## 설치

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

## 빠른 시작

1. **Alt+Q**를 누른 채로 있으세요. 포인터 위치에서 휠이 열립니다.
2. 원하는 자리를 가리키거나 방향키를 누르세요.
3. 키에서 손을 떼면 선택됩니다. 클릭이나 **Enter**도 됩니다. 하위 메뉴가 있는 자리는 두 번째 링을 엽니다.
4. 가운데에서 손을 떼거나 **Escape**를 눌러 휠을 닫으세요.
5. 텍스트를 선택하고 **Alt+Q**를 다시 누른 채로 있어 보세요. 그 텍스트 전용 휠이 열립니다.

이것이 **Quick** 모드입니다. 설정의 **How to pick**에서 고르는 **Manual** 모드에서는 **Alt+Q**를 한 번 누른 다음 클릭합니다.

모든 키는 [사용자 가이드](../USER-GUIDE.md#keys)에 있습니다.

## 드래그해서 변환

1. 파일 탐색기에서 하나 이상의 파일을 드래그하기 시작하세요. 마우스 버튼을 계속 누르고 있으세요.
2. **Alt+Q**를 누르세요. 이 파일들을 바꿀 수 있는 형식들이 휠에 나타납니다.
3. 휠이 파일을 바로 받습니다. 마우스 버튼에서 손을 떼고 형식을 고르세요.

새 파일은 원본 옆에 저장됩니다. 원본은 바뀌지 않으며, 아무것도 덮어쓰지 않습니다. 이미지, PDF, 동영상, 오디오, 자막, 문서, 스프레드시트, 데이터, 압축 파일, 전자책, 글꼴, 3D 모델, 지도, 연락처, 도면을 지원합니다. [전체 형식 목록](../USER-GUIDE.md#what-it-converts)과 제한 사항은 사용자 가이드에 있습니다.

## 이미지 업스케일

PC에서 실행되는 AI 모델로 이미지의 가로와 세로를 2, 4, 8 또는 16배 키울 수 있습니다. 설정의 **Add-ons**(추가 기능) 페이지에서 모델을 다운로드한 다음, 변환 휠의 **Tools**(도구) 페이지에서 **Upscale**(업스케일)을 선택하세요. Vulkan을 지원하는 그래픽 카드가 필요하며, 결과물은 최대 268메가픽셀입니다.

## 링크에서 다운로드

링크를 드래그하고 **Alt+Q**를 누르면 휠이 받습니다. 동영상을 해당 링크가 제공하는 화질의 MP4, WEBM 또는 MKV로 저장하거나, 오디오만 MP3, M4A 또는 Opus로 저장하거나, 자막을 저장할 수 있습니다. 이 기능은 yt-dlp를 사용하며, 설정의 **Add-ons** 페이지에서 다운로드할 수 있습니다. 권리가 있는 것만 다운로드하세요. 많은 사이트가 이용약관에서 이를 금지합니다.

## 설정

트레이 아이콘을 마우스 오른쪽 버튼으로 클릭하고 **Settings**(설정)를 선택하세요. 앱, 웹사이트, 하위 메뉴 같은 타일을 휠의 자리에 드래그해 넣고, 자리를 드래그해 옮기고, **Bin**(휴지통)에 놓아 삭제할 수 있습니다. 파일, 프로그램, 웹 링크도 자리에 바로 놓을 수 있습니다. 단축키를 바꾸거나 **Start with Windows**(Windows 시작 시 자동 실행)를 켜고, 변환된 파일을 저장하는 방식도 정할 수 있습니다. 변경 사항은 자동으로 저장되며, **Undo**(실행 취소)로 휠 변경 내역을 하나씩 되돌릴 수 있습니다.

Whirl을 처음 실행하면 기본 아이콘이나 단순한 원으로 표시된 휠 위의 앱들이 자체 아이콘을 가져옵니다. 직접 고른 아이콘은 절대 바뀌지 않습니다.

## 문서

- [사용자 가이드](../USER-GUIDE.md): 할 수 있는 모든 것.
- [아키텍처](../ARCHITECTURE.md): Whirl이 만들어진 방식.
- [개발](../DEVELOPING.md): 빌드, 테스트, 릴리스.
- [변경 기록](../../CHANGELOG.md): 버전별 변경 사항.

## 보안 및 개인정보 보호

- 계정 없음, 추적 없음. Whirl은 스스로 업데이트하지 않으며, 다운로드 도구에는 **Update**(업데이트) 버튼이 있습니다.
- 파일은 내 PC에서 변환되고 업스케일됩니다. 업로드되지 않습니다.
- Whirl이 스스로 인터넷에 연결하는 경우는 딱 하나입니다. 휠에 넣은 웹사이트의 아이콘을 그 웹사이트에 요청할 때뿐입니다. 이 기능은 끌 수 있습니다.
- 추가 기능은 **Download**(다운로드) 또는 **Update** 버튼을 누를 때만 가져옵니다. 링크는 휠이 받은 뒤에만 조회합니다.
- 선택한 텍스트에서 **Search**(검색)를 누르면 브라우저에서 해당 텍스트로 Google 검색이 열립니다.
- `config.json`에는 선택했을 때 실행되는 명령어가 들어 있습니다. 신뢰할 수 없는 사람이 만든 파일은 사용하지 마세요.

자세한 내용과 문제 신고 방법은 [SECURITY.md](../../SECURITY.md)에 있습니다.

## 제거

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

- 아이콘은 이 프로젝트의 아이콘 라이브러리에서 가져왔습니다. 일부는 [Lucide](https://lucide.dev)(ISC)를 다시 그린 것이며, 그중 일부는 [Feather](https://github.com/feathericons/feather)(MIT)에서 비롯되었습니다.
- 변환기는 수정하지 않은 [FFmpeg](https://ffmpeg.org)를 GNU Lesser General Public License 버전 2.1 이상에 따라 사용합니다. 소스는 [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz)에 있으며, 각 릴리스에는 `Whirl-<version>-media-sources.zip`으로 소스가 함께 제공됩니다.
- FFmpeg에는 LAME, libopus, libvorbis, libogg, libvpx, libwebp, dav1d, zlib 및 mingw-w64 런타임이 포함되어 있으며, 각자 고유한 라이선스가 적용됩니다.
- 추가 기능은 설치 파일에 포함되어 있지 않으며 설정에서 다운로드합니다. yt-dlp(GPL-3.0-or-later), QuickJS-NG(MIT), Real-ESRGAN-ncnn-vulkan(MIT), Real-ESRGAN 모델(BSD-3-Clause), Philip Hofmann의 4xHFA2k(CC BY 4.0, ncnn으로 변환)입니다.
- 다른 모든 라이선스는 Whirl과 함께 설치되는 `THIRD-PARTY-NOTICES.txt`에 있습니다. 트레이 메뉴의 **Licences**(라이선스) 항목을 누르면 열립니다.
- Whirl은 Kando와 Arc에서 영감을 받았습니다. 두 프로젝트 또는 Microsoft와 제휴하거나 승인받은 관계가 아닙니다. Windows는 Microsoft의 상표입니다.
