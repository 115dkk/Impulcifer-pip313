# Impulcifer-py313

[![PyPI version](https://badge.fury.io/py/impulcifer-py313.svg)](https://badge.fury.io/py/impulcifer-py313)

Impulcifer-py313은 [Jaakko Pasanen의 Impulcifer](https://github.com/jaakkopasanen/impulcifer)를 바탕으로 한 포크입니다. 귀에 넣은 바이노럴 마이크로 스피커 소리를 녹음하고, 그 녹음으로 헤드폰에서 스피커를 재현하는 개인 BRIR WAV를 만듭니다. 만든 파일은 HeSuVi(Equalizer APO), JamesDSP, Hangloose Convolver 같은 컨볼버에 넣어 쓸 수 있습니다.

지금 정식 버전은 3.x입니다. 2.x까지는 이 처리를 Python과 NumPy·SciPy·Matplotlib으로 했고, 3.x는 같은 처리를 컴파일 언어로 다시 써서 실행 파일 하나로 돌립니다. 화면은 기본으로 운영체제에 들어 있는 웹뷰(Windows의 WebView2, macOS의 WKWebView)로 표시하고, 설정에서 고르면 웹뷰를 쓰지 않는 [네이티브 화면](#네이티브-화면)으로 바꿀 수 있습니다. 그래서 앱에는 Python 런타임이 들어가지 않고, Windows·macOS 앱에는 브라우저 엔진도 들어가지 않습니다. 그 결과 Windows 설치 파일이 209 MiB에서 41 MiB로, 데모 데이터 처리 시간이 5.6초에서 1.9초로 줄었습니다. 설치 크기, 처리 시간, 메모리를 2.x와 나란히 잰 표는 [2.x와 3.x 측정값](docs/2x-vs-3x.md)에 있습니다. 처리 결과는 단계마다 2.x의 출력과 대조해 허용 오차 안에서 맞췄습니다.

PyPI 패키지 `impulcifer-py313`도 3.x로 계속 올라갑니다. 3.x 패키지에는 CLI와 Python API가 들어 있고, 따로 설치되는 의존 패키지는 없습니다. 2.x(Python 판)는 유지보수 라인으로 남아 있습니다. 변경 내역은 [CHANGELOG.md](CHANGELOG.md)에 있습니다.

## 지원 환경

| 형태 | 플랫폼 | 필요한 것 |
| --- | --- | --- |
| 앱 | Windows 10/11 x64 | Microsoft Edge WebView2 런타임이 있어야 합니다(Windows 11에는 기본으로 들어 있습니다). |
| 앱 | macOS (Apple Silicon) | Intel Mac에서는 앱을 쓸 수 없습니다. |
| 앱 | Linux x86_64 (AppImage) | FUSE 2(`libfuse2`)가 있어야 합니다. Ubuntu 22.04에서 빌드하므로 그보다 오래된 배포판에서는 실행되지 않을 수 있습니다. |
| 앱 | Android 11 이상 (arm64) | 녹음 기능은 없고, 처리와 출력 복원을 합니다. 측정 폴더를 읽고 결과를 저장하려면 '모든 파일 접근'을 허용해야 합니다. |
| PyPI 패키지 | Python 3.9 이상 | Windows x64, macOS(Apple Silicon), Linux x86_64(glibc 2.28 이상)에서는 미리 빌드한 휠을 받습니다. |

PyPI 휠이 없는 플랫폼(Intel Mac, Linux ARM 등)에서는 pip가 소스 배포본을 받아 직접 빌드하므로 Rust 1.100 이상이 있어야 합니다([rustup](https://rustup.rs)으로 설치). Rust가 아예 없으면 빌드 도구(maturin)가 임시로 설치해 씁니다.

## 설치

### 앱

[GitHub Releases의 최신 릴리스](https://github.com/115dkk/Impulcifer-pip313/releases/latest)에서 운영체제에 맞는 파일을 받아야 합니다.

| 운영체제 | 파일 |
| --- | --- |
| Windows | `Impulcifer-win-Setup.exe`(설치) 또는 `Impulcifer-win-Portable.zip`(압축을 풀어 바로 실행) |
| macOS | `Impulcifer-<버전>-macOS.dmg` |
| Linux | `Impulcifer-<버전>-x86_64.AppImage` |
| Android | `Impulcifer-<버전>-aarch64.apk` |

Linux에서는 받은 AppImage에 실행 권한을 줘야 실행할 수 있습니다.

```bash
chmod +x Impulcifer-*-x86_64.AppImage
./Impulcifer-*-x86_64.AppImage
```

Android에서는 받은 APK를 열어 설치합니다. Play 스토어에 올린 앱이 아니므로, 처음 설치할 때 파일을 연 앱(브라우저나 파일 관리자)에 '출처를 알 수 없는 앱 설치'를 허용해야 합니다. 앱을 처음 열면 측정 폴더를 고르는 자리에서 '모든 파일 접근'을 켜 달라고 안내합니다. '설정 열기'를 누르면 나오는 시스템 화면에서 Impulcifer를 허용하고 앱으로 돌아오면 됩니다.

### PyPI 패키지 (CLI와 Python API)

가상 환경 안에 설치하기를 권합니다.

```bash
python -m venv venv
source venv/bin/activate        # Windows에서는 venv\Scripts\activate
pip install impulcifer-py313
```

`uv`를 쓴다면 `uv pip install impulcifer-py313`으로 설치할 수 있습니다. 설치하면 `impulcifer` 명령과 Python API(`import impulcifer`)를 쓸 수 있고, `impulcifer_gui`로 앱 화면을 띄울 수 있습니다. `impulcifer_gui`는 처음 실행할 때 같은 버전의 앱(Windows 34 MiB, macOS 32 MiB, Linux 115 MiB)을 GitHub Releases에서 받아 릴리스의 SHA256SUMS.txt로 확인한 뒤 사용자 캐시에 두고 실행합니다. 그래서 처음 한 번은 인터넷에 연결돼 있어야 하고, 그다음부터는 받은 앱을 바로 실행합니다. 받은 앱은 릴리스 앱과 같은 프로그램이므로 녹음도 할 수 있습니다.

### 2.x를 계속 쓰려면

2.x는 PyPI와 [v2.14.3 릴리스](https://github.com/115dkk/Impulcifer-pip313/releases/tag/v2.14.3)에 남아 있습니다. pip로 2.x를 설치하려면 버전을 3 미만으로 고정해야 합니다. 2.x PyPI 패키지는 Python 3.9~3.14를 지원하고, `impulcifer_gui`(CustomTkinter 화면)와 `impulcifer_webview`(웹뷰 화면) 명령을 함께 설치합니다.

```bash
pip install "impulcifer-py313<3"
```

2.x 웹뷰 화면을 pip 환경에서 쓰려면 `pip install "impulcifer-py313[webview]<3"`로 설치해야 합니다. Linux에서는 그 전에 WebKitGTK와 PyGObject 빌드용 시스템 패키지를 설치해야 합니다(Debian/Ubuntu 기준).

```bash
sudo apt-get install -y gir1.2-gtk-3.0 gir1.2-webkit2-4.1 \
  libgirepository1.0-dev libgirepository-2.0-dev libcairo2-dev pkg-config gcc python3-dev
```

Arch 계열 배포판의 AUR 패키지 [`impulcifer-py313-bin`](https://aur.archlinux.org/packages/impulcifer-py313-bin)으로는 2.x만 설치할 수 있습니다. 3.x를 쓰려면 AppImage를 받아야 합니다.

## 업데이트

앱은 실행 중에 새 버전을 확인하고, 사용자가 허락하면 내려받아 설치합니다. Windows는 Velopack으로, macOS와 Linux는 서명을 확인한 업데이트 파일로 설치합니다. 다만 macOS와 Linux의 네이티브 화면은 새 버전을 알리고 릴리스 페이지를 여는 데까지만 하므로, 파일을 직접 받아 설치해야 합니다. 2.x 앱에서 업데이트를 확인해도 3.x가 새 버전으로 표시됩니다.

Android 앱은 새 버전을 알려 주는 데까지만 합니다. '다운로드'를 누르면 브라우저에서 새 APK를 받을 수 있고, 다 받은 파일을 열면 기존 앱 위에 설치됩니다. 설정과 측정 폴더는 그대로 남습니다.

PyPI 패키지는 다음 명령으로 갱신할 수 있습니다.

```bash
pip install --upgrade impulcifer-py313
```

pip로 설치한 2.x를 이 명령으로 갱신하면 3.x로 올라갑니다. 그 뒤로 `impulcifer_gui`는 3.x 앱을 띄우고, `impulcifer_webview`와 `impulcifer_gui_legacy` 명령은 사라집니다. 2.x 화면을 계속 쓰려면 위의 `"impulcifer-py313<3"`로 고정해야 합니다. pip 패키지를 갱신하면 `impulcifer_gui`는 다음 실행 때 새 버전의 앱을 받습니다.

## 사용법

### 앱

설치한 앱을 실행하거나, pip로 설치했다면 `impulcifer_gui`를 실행해야 합니다. 앱은 다섯 메뉴로 나뉩니다.

* **녹음:** 스피커마다 sweep을 재생하고 바이노럴 마이크로 녹음합니다. 기본으로는 sweep 파일 없이 sweep을 즉석에서 만들어 재생하고, 스피커 순서와 트랙 레이아웃(mono, stereo, 5.1, 7.1, 7.1.4, 7.1.6, Dolby Atmos 9.1·9.1.4·9.1.6, Auro-3D 13.1, NHK 22.2, Dolby Atmos 24.1.10, DTS:X Pro 30.2)을 고를 수 있습니다. 트랙 레이아웃을 고르면 앱이 그 레이아웃의 스피커를 LFE만 빼고 장치 채널 순서대로 스피커 칸에 모두 넣습니다. 녹음 파일 이름도 이 목록을 따르므로, 7.1을 고르고 바로 녹음하면 처리 단계가 그대로 읽는 `FL,FR,FC,BL,BR,SL,SR.wav`가 생깁니다. 일부 스피커만 측정하려면 칸에서 나머지를 지우십시오. 몰입형 레이아웃을 고르면 장치 채널별 스피커 코드도 표시됩니다. 9.1 계열은 Dolby와 Apple의 순서라서 사이드(SL, SR)가 5·6번, 리어(BL, BR)가 7·8번 채널이고, 2.x에서 온 7.1 계열은 그 반대입니다. macOS의 HDMI·DisplayPort 출력은 리시버의 순서(3번 LFE, 4번 FC, 5·6번 사이드, 7·8번 리어)로 채널을 받으므로, 녹음 화면의 '채널 순서'가 '자동'이면 그런 출력에서 sweep을 그 순서로 냅니다. 출력이 HDMI인지 알 수 없는 통합 기기에서는 'HDMI'를 직접 고르십시오(ADR 0012). 특수한 녹음에는 sweep 파일을 재생하는 방식을 쓸 수 있습니다. 앱은 스피커 녹음을 `FL,FR.wav` 같은 이름으로, 헤드폰 보정 녹음을 `headphones.wav`로 저장하며, 이전 녹음을 덮어쓰지 않습니다. 헤드폰을 다시 녹음하면 `headphones_n.wav`, `headphones_nn.wav`처럼 녹음할 때마다 `n`이 하나씩 늘어납니다. 처리 단계는 기본으로 `headphones.wav`를 읽으므로 나중 녹음을 쓰려면 헤드폰 보정 칸에 그 파일을 적으십시오. 스피커 녹음이 앱을 켠 뒤 직접 만들지 않은 파일을 바꿔 쓰게 되면, 앱은 그 녹음부터 앱을 닫을 때까지 그 폴더로 하는 녹음(헤드폰 포함)을 하위 폴더 `n`(이미 있으면 `nn`, `nnn`…)에 모읍니다. 그 세트를 처리하려면 하위 폴더를 측정 폴더로 고르십시오. 같은 실행 안에서 다시 녹음한 단계는 그 실행의 녹음을 바꿉니다. 스피커가 한두 대뿐이라면 '머리 돌려 측정'에서 스피커 구성과 측정할 배치(5.1, 7.1, 9.1, 스피커 한 대라면 스테레오도)를 고르십시오. 높이 스피커는 머리를 돌려서 잴 수 없습니다. 앱이 단계마다 어느 쪽으로 몇 도 돌아야 하는지를 머리와 스피커를 위에서 본 그림과 문장으로 표시하고, 녹음 버튼을 누르면 8초 뒤에 녹음을 시작합니다. 녹음이 끝나면 앱은 클리핑, 너무 작은 음량, 잡음, 왼쪽과 오른쪽이 바뀐 녹음, 한쪽 마이크가 거의 잡히지 않거나 극성이 반대인 녹음, 좌우 마이크가 바뀐 녹음, 스피커 왜곡, 스피커 사이의 상대 극성을 검사합니다. 다른 스피커 대부분과 극성이 반대인 스피커는 다시 배선하고 녹음하라고 경고하며, 수가 같아 어느 쪽이 반대인지 정할 수 없을 때도 따로 알립니다. 머리가 소리를 가리지 않는 120 Hz 아래에서 두 입력의 레벨이 3 dB 이상 다르면 입력 감도 차로 경고하고, 헤드폰 보정 녹음은 같은 폴더의 스피커 녹음과 견주어 최종 BRIR의 좌우 차가 2 dB 이상이 될 때 경고합니다(두 녹음에서 마이크를 다른 입력에 꽂으면 감도 차가 보정에서 두 배가 됩니다). 머리 돌려 측정에서는 두 귀에 소리가 도착한 시간차로 실제로 돈 각도를 추정해 너무 많이 돌았거나 덜 돌았으면 경고합니다. 같은 각도여야 하는 측정(FL과 FR 등)끼리 시간차가 크게 다르거나 단계 사이에 음량이 바뀌어도 경고하며, 이 비교는 같은 폴더에서 따로 녹음한 측정 사이에도 적용됩니다. 녹음 중에는 취소할 수 있고, 취소한 녹음은 파일을 남기지 않습니다. 출력 장치의 채널이 고른 배치보다 적으면 녹음은 그대로 진행하되, 장치에 없는 채널의 스피커는 sweep이 나오지 않는다고 녹음 화면과 확인 창에서 미리 알려 줍니다.
* **처리:** 녹음 폴더에서 BRIR을 만듭니다. 테스트 신호는 녹음에서 자동으로 알아내며, '폴더 분석' 버튼으로 알아낸 샘플레이트·sweep 길이·신뢰도를 처리 전에 볼 수 있습니다. 테스트 신호를 파일로 지정했는데 그 파일이 폴더의 스피커 녹음이나 헤드폰 녹음과 맞지 않으면, 파일 칸 아래에 맞지 않는 녹음과 그 녹음의 sweep 길이가 표시되고 작업 기록에도 경고가 남습니다. 처리 중에는 취소할 수 있습니다.
* **출력 복원:** 남아 있는 출력 파일로 빠진 형식을 다시 만듭니다. 아래 '출력 파일'에 자세히 적었습니다.
* **설정:** 언어(9개), 테마(다크, 라이트, 시스템), 레이아웃 프리셋, 앱을 시작할 때 열 화면을 고를 수 있습니다. Studio는 고급 옵션을 음색·레벨, 시간 응답, 출력 파일, 보정·그래프 네 탭으로 나눠 탭마다 켜고 끄며, Stable은 2.x의 CustomTkinter 화면처럼 한 목록으로 보여 줍니다.
* **정보:** 버전, 시스템 정보, 프로젝트 링크를 보여 줍니다.

옵션 위에 마우스를 올리면 짧은 설명이 나옵니다.

#### 네이티브 화면

데스크톱 앱에는 웹뷰 화면 말고도 GPU로 직접 표시하는 네이티브 화면이 있습니다. 2.x의 CustomTkinter 화면처럼 배치했고, 녹음과 처리의 모든 옵션을 쓸 수 있습니다. 같은 설정으로 처리하면 결과 파일도 같습니다.

설정의 '기본 인터페이스'에서 '네이티브'를 고르고 앱을 다시 시작하면 열립니다. 이번 한 번만 열어 보려면 앱을 `--frontend=native`로 실행하십시오. 돌아가려면 네이티브 화면의 설정에서 'WebView'를 고르거나 `--frontend=webview`로 실행하면 됩니다.

네이티브 화면은 아직 시험 중이라 기본값은 웹뷰입니다. 네이티브 화면이 열리지 않으면 다음 실행 때 앱이 웹뷰 화면으로 돌아가고 그 사실을 알려 줍니다. Android 앱에는 네이티브 화면이 없습니다.

Android 앱에는 녹음을 뺀 네 메뉴(처리, 출력 복원, 설정, 정보)가 화면 아래에 있습니다. 측정은 다른 기기에서 하고, 그 폴더를 휴대폰에 옮겨 와서 처리합니다. 처리 옵션은 데스크톱의 Studio와 같습니다. 폴더와 파일은 앱 안의 탐색기로 고르며, 결과는 고른 측정 폴더에 저장됩니다. 처리를 시작하면 진행 화면이 올라오고, 끝나면 출력 폴더의 경로와 양 귀 시차 보고를 보여 줍니다. 옵션 옆의 ⓘ를 누르면 설명이 아래에서 올라옵니다.

### CLI

`--dir_path`로 측정 폴더를 지정해야 합니다. 옵션은 2.x와 같습니다. 저장소의 `data/demo`에는 바로 처리해 볼 수 있는 데모 녹음이 있습니다.

```bash
impulcifer --dir_path "data/demo" --plot
```

전체 옵션은 `impulcifer --help`로 확인할 수 있습니다.

### Python API

```python
import impulcifer
from impulcifer import impulcifer_native as native

# 처리 옵션을 CLI와 같은 이름의 키워드 인자로 넘기면 hesuvi.wav의 경로를 돌려받습니다.
path = impulcifer.main(dir_path="measurements", vbass=True)

# 진행률과 로그가 필요하면 native.run에 콜백을 넘겨야 합니다.
native.run(
    {"dir_path": "measurements"},
    progress=lambda event: print(event["progress"], event["message"]),
)
```

`decay`를 숫자나 스피커별 딕셔너리로 넘길 때는 초 단위로 줘야 합니다(CLI는 밀리초). 이 밖에 `impulcifer.detect_sweep(폴더)`, `impulcifer.generate_sweep_set(폴더)`, `impulcifer.recover_brir_outputs(폴더)`를 쓸 수 있습니다.

## 입력 파일

`--dir_path`로 지정한 폴더에 측정 파일과 보정 파일을 둬야 합니다.

| 파일 | 설명 |
| --- | --- |
| `FL,FR.wav`, `FC.wav`, `SL,SR.wav` 등 | 스피커 측정 파일입니다. 파일 이름의 스피커 이름을 보고 채널을 판단합니다. `FC,X.wav`의 `X`는 건너뛸 sweep 자리입니다(센터 스피커를 스테레오 분절 sweep으로 녹음했을 때 나머지 한쪽). 원본 Impulcifer와 같은 규칙입니다. 3.x는 FL·FR·FC·BL·BR·SL·SR·WL·WR·TFL·TFR·TSL·TSR·TBL·TBR에 몰입형 포맷용 코드 25개(높이층 `HFL`·`HFC`·`HBL`, 천정 `TC`, 바닥 `DFL`·`DFC`, Atmos의 `SL1`·`SL2`·`BL1`·`BL2` 등)를 더해 모두 40개를 읽습니다. 코드는 위치를 가리키며 포맷 라벨과 다를 수 있습니다(22.2의 FL은 왼쪽 60°라서 `WL`입니다). 전체 표는 [채널 순서 문서](docs/brir-channel-order.md#3x-몰입형-포맷)에 있습니다. |
| `headphones.wav` | 기본 헤드폰 보정 측정 파일입니다. `--headphone_compensation_file`로 다른 파일을 지정할 수 있고, REW·Dirac Live 측정 파일로 대신할 수도 있습니다. 다시 녹음한 `headphones_n.wav` 등을 함께 고르면 그 평균으로 보정합니다(`--headphone_files`). |
| `room-target.csv` | 룸 보정 목표 응답입니다. 없으면 평탄한 목표를 씁니다. |
| `room-mic-calibration.csv` 또는 `room-mic-calibration.txt` | 룸 측정 마이크 보정 파일입니다. 없으면 마이크 보정을 건너뜁니다. |
| REW `.mdat` 또는 Dirac Live `.liveproject` | 폴더의 스피커 측정 파일, `headphones.wav`, `room-*.wav`를 대신할 수 있는 측정입니다. 폴더 밖에 있어도 됩니다. 아래 [REW와 Dirac Live 측정 파일](#rew와-dirac-live-측정-파일)을 참고하세요. |
| 녹음 파일 하나 | 모든 스피커의 sweep을 한 파일에 이어 녹음한 WAV입니다. 폴더의 스피커 측정 파일을 대신하고, 폴더 밖에 있어도 됩니다. 아래 [한 파일에 이어 녹음한 스피커 측정](#한-파일에-이어-녹음한-스피커-측정)을 참고하세요. |
| `eq.csv`, `eq-left.csv`, `eq-right.csv` | Custom EQ 파일입니다. `eq.csv`는 양쪽 공통, `eq-left.csv`와 `eq-right.csv`는 좌우 개별 EQ입니다. 같은 이름의 `.txt`(예: `eq.txt`)도 읽습니다. |
| `test.wav` | 녹음 때 쓴 sweep입니다. 녹음 화면에서 sweep 설정을 바꿔 녹음하면 자동으로 저장되고, 처리할 때 그대로 씁니다. |

Custom EQ 파일은 두 가지 형식을 읽습니다. 형식은 확장자가 아니라 내용으로 판별합니다.

* **AutoEQ 결과 CSV:** `frequency,raw,error,...` 형식입니다. error 열이 없는 2열(`주파수 게인`) 파일은 값을 그대로 적용할 EQ 게인 곡선으로 읽습니다.
* **EqualizerAPO(-XT) 설정 텍스트:** `Preamp:`, `Filter n: ON PK Fc ... Hz Gain ... dB Q ...`, `GraphicEQ:` 형식입니다. AutoEQ의 ParametricEQ.txt·GraphicEQ.txt 내보내기와 EqualizerAPO-XT에서 저장한 설정을 그대로 쓸 수 있습니다. 크기 응답으로 나타낼 수 있는 명령(Filter 바이쿼드·IIR, Preamp, GraphicEQ, `Convolution`)은 적용하고, 나타낼 수 없는 명령(`Copy`, `Delay`, `MultiConvolution`, VSTPlugin 등)은 경고를 남기고 건너뜁니다. `Convolution:`은 IR 파일의 크기 응답만 반영하고(위상 제외), EqualizerAPO처럼 샘플레이트가 다르면 적용하지 않습니다. `Channel: L`·`Channel: R` 구간은 좌우 EQ 곡선에 따로 적용하고, `Include:`는 같은 폴더 기준 상대 경로면 따라 들어가며, `If: sampleRate == 48000` 같은 단순한 샘플레이트 조건은 평가합니다(그 밖의 조건식 구간은 건너뜁니다).

### REW와 Dirac Live 측정 파일

REW가 저장한 측정 파일(`.mdat`)과 Dirac Live 프로젝트(`.liveproject`)에는 이미 임펄스 응답이 들어 있습니다. Impulcifer의 sweep으로 다시 잴 필요 없이 아래 세 입력으로 쓸 수 있습니다. 같은 파일을 여러 용도에 써도 되고, 대응은 용도마다 따로 정합니다. 결과 파일과 나머지 입력(`room-target.csv`, `room.wav`, EQ 파일)은 지금처럼 녹음 폴더를 씁니다.

| 용도 | 대신하는 파일 | 앱에서 고르는 곳 | CLI |
| --- | --- | --- | --- |
| BRIR 측정 | 폴더의 스피커 측정 파일(`FL,FR.wav` 등) | 입력 파일 칸의 BRIR 측정 | `--brir_measurement_file` |
| 헤드폰 측정 | `headphones.wav` | 헤드폰 보정 칸 | `--headphone_measurement_file` |
| 룸 측정 | `room-*.wav` | 룸 보정 칸 | `--room_measurement_file` |

측정마다 어느 스피커의 어느 귀인지 정해야 합니다. 앱에서는 파일을 읽어 자동으로 정한 대응이 나오고, 그 자리에서 고칠 수 있습니다.

**BRIR 측정.** 바이노럴 마이크를 귀에 넣고 REW나 Dirac Live로 스피커를 잰 파일입니다. macOS처럼 Impulcifer가 8채널을 넘는 sweep을 낼 수 없는 환경에서도, 리시버의 Dirac Live가 낸 sweep으로 BRIR을 만들 수 있습니다.

* 측정 하나가 한쪽 귀입니다. 쓰는 스피커마다 두 귀가 모두 있어야 하고, FL은 꼭 있어야 합니다. 다른 스피커를 FL에 맞춰 정렬하기 때문입니다.
* **REW:** 측정 이름에서 스피커와 귀를 읽습니다(`FL left`, `FL 오른쪽`). 귀가 적히지 않은 측정은 자동으로 대응하지 않습니다. 두 귀를 한 번에 재거나 타이밍 기준을 써야 두 귀의 시간차가 남습니다.
* **Dirac Live:** 마이크 입력이 하나이므로 두 귀를 서로 다른 위치에서 잽니다. 가장 낮은 위치를 왼쪽 귀, 그다음 위치를 오른쪽 귀로 보며, 다른 위치를 고를 수도 있습니다.
* 폴더의 스피커 측정 파일과 섞어 쓰지는 않습니다. 두 출처는 레벨 기준이 달라서, 섞으면 스피커 사이 레벨이 틀어집니다.
* 작업 기록에 스피커마다 두 귀의 시간차가 나옵니다. 시간차가 1 ms를 넘거나 옆쪽 스피커의 시간차가 모두 0이면 경고합니다. Dirac Live에서 위치 사이 지연이 바뀌었거나, 타이밍 기준 없이 두 귀를 따로 잰 경우에 이렇게 됩니다.
* 프로젝트의 마이크 보정 곡선은 쓰지 않습니다. 같은 바이노럴 마이크로 잰 헤드폰 측정이 마이크 응답을 지우기 때문입니다.

**헤드폰 측정.** 왼쪽 이어컵을 왼쪽 귀에서, 오른쪽 이어컵을 오른쪽 귀에서 잰 측정 두 개를 고릅니다. REW는 이름의 귀 단어(`left`, `R`, `왼쪽` 등)로 정하고, 그런 이름이 없는데 측정이 둘뿐이면 파일 순서로 정합니다. Dirac Live는 FL 열을 왼쪽 귀 위치에서, FR 열을 오른쪽 귀 위치에서 씁니다.

**룸 측정.** 측정 마이크로 잰 응답을 룸 보정과 가상 룸 튜닝에 씁니다. 측정 파일을 정하면 폴더의 `room-*.wav`는 읽지 않습니다.

* **REW:** 측정 이름에서 스피커와 귀를 읽습니다. `FL left`는 FL의 왼쪽 귀 위치이고, `L P1`처럼 귀가 없으면 두 귀 위치에 같은 측정을 씁니다. 임펄스 응답이 없는 측정(주파수 응답만 가져온 것 등)은 쓸 수 없습니다.
* **Dirac Live:** 스피커 이름(`Left`, `LeftSurround` 등)에서 스피커를 읽고, 두 귀 위치에 위치 1(Dirac Live의 주 청취 위치)을 씁니다. 다른 위치를 귀 위치로 고를 수도 있습니다. Dirac Live의 응답은 0.68초라서, 룸 EQ가 측정의 잡음 바닥으로 부스트를 제한하는 검사(1초 이상 필요)는 건너뜁니다. 최대 부스트와 저역 롤오프 검출은 그대로 적용됩니다. 프로젝트에 마이크 보정 곡선이 들어 있으면, 마이크 보정 파일을 따로 정하지 않았을 때 그 곡선을 씁니다. 프로젝트의 측정만 읽고 필터 설계는 읽지 않습니다.

BRIR 측정과 룸 측정의 서브우퍼는 `LFE`와 `LFE2`에 대응합니다. 자동 대응은 서브우퍼로 표시된 스피커(REW는 이름에 `Sub`가 든 측정)를 차례로 `LFE`, `LFE2`에 놓습니다. 두 측정은 다음처럼 쓰입니다. 자세한 내용은 아래 [서브우퍼와 LFE 트랙](#서브우퍼와-lfe-트랙)을 참고하세요.

* 귓속에서 잰 서브우퍼(BRIR 측정)는 그대로 채널 순서 파일의 LFE 트랙이 됩니다.
* 룸 측정의 서브우퍼는 그 LFE 트랙을 보정하는 데 쓰고, 귓속에서 잰 서브우퍼가 없으면 LFE 트랙을 직접 만듭니다.

두 형식의 세부와 자동 대응 규칙은 [외부 측정 문서](docs/rust/EXTERNAL_MEASUREMENTS.md)에, 결정 근거는 ADR 0010(룸 측정), ADR 0011(BRIR·헤드폰 측정), ADR 0016(서브우퍼와 LFE), ADR 0017(룸 측정의 서브우퍼)에 있습니다.

### 서브우퍼와 LFE 트랙

채널 순서 파일(`atmos_9.1.4.wav` 등)의 LFE 트랙은 슬롯(`LFE`, `LFE2`)마다 다음 순서로 정합니다.

1. 귓속에서 잰 서브우퍼(단일 녹음 파일의 `LFE`, BRIR 측정 파일의 대응)가 있으면 그 응답을 씁니다.
2. 없으면 룸 측정의 서브우퍼로 만듭니다. 룸 측정은 측정 마이크로, BRIR은 귓속 마이크로 쟀으므로 레벨 기준이 다릅니다. 두 측정에 함께 든 스피커(셋 이상 필요)에서 100~250 Hz의 레벨 차를 재어 그 차만큼 옮깁니다. 그래서 방에서 맞춰 둔 서브우퍼와 스피커의 레벨 관계가 그대로 남습니다. 이 저음 대역에서는 머리가 소리를 거의 바꾸지 않으므로, 측정 마이크로 잰 서브우퍼 응답을 귓속 응답 대신 쓸 수 있습니다.
3. 둘 다 없으면 `--lfe_mode`(LFE 채널 설정)를 따릅니다.

LFE 트랙은 서브우퍼 자체의 지연과 울림을 그대로 담되, 소리가 도착하는 시점은 스피커와 맞춥니다. 그리고 리시버가 LFE 채널에 거는 것과 같은 120 Hz 저역 통과 필터를 늘 겁니다.

룸 보정을 켜면 룸 측정의 서브우퍼로 LFE 트랙의 크기도 보정합니다. 서브우퍼의 대역(저역 롤오프 또는 20 Hz부터, 대역의 위 끝 또는 120 Hz까지) 안에서 방 모드의 피크를 깎고(24 dB까지) 딥을 메웁니다(6 dB까지). 기준은 그 대역의 중앙값이라 LFE의 레벨은 바뀌지 않으며, 룸 보정 모드와 관계없이 같은 규칙을 씁니다. 룸 측정은 룸 보정을 켰을 때만 읽으므로, 룸 측정으로 LFE를 만드는 일도 그때만 합니다.

서브우퍼를 둘 쟀으면(`LFE`, `LFE2`) LFE 채널이 둘인 포맷(NHK 22.2, DTS:X Pro 30.2)은 둘을 따로 쓰고, LFE 채널이 하나인 포맷은 두 서브우퍼의 응답을 더해 씁니다. 방에서 LFE 신호 하나가 두 서브우퍼에서 함께 나오는 것과 같고, 레벨은 한 대일 때보다 높습니다. 더했다는 사실은 작업 기록과 출력 폴더의 `README.md`에 LFE 트랙의 원본으로 적힙니다. 서브우퍼 하나만 쓰려면 `LFE2`를 배정하지 마십시오(ADR 0018). 세부 규칙은 [LFE 문서](docs/rust/LFE.md)에 있습니다.

### 한 파일에 이어 녹음한 스피커 측정

Dirac Live나 REW가 스피커마다 sweep을 내는 동안 귓속 마이크를 따로 녹음했다면, 그 녹음 파일 하나를 BRIR 측정으로 쓸 수 있습니다. 앱에서는 입력 파일 칸의 BRIR 측정에서 '단일 녹음 파일'을 고르고, CLI에서는 `--brir_recording_file`을 지정하세요. 파일 이름은 자유이고 폴더 밖에 있어도 됩니다. 결과 파일과 나머지 입력은 녹음 폴더를 씁니다.

* **스피커 순서:** 녹음에 든 sweep을 재생한 순서대로 적으세요(`--brir_recording_speakers=FL,FC,FR,SR,BR,BL,SL,LFE,X`). 코드는 스피커 측정 파일의 이름에 쓰는 것과 같습니다. 서브우퍼는 `LFE`와 `LFE2`, 쓰지 않을 sweep은 `X`입니다. Dirac Live는 마지막에 첫 스피커를 한 번 더 재생하므로 그 자리에는 `X`를 적으세요. FL은 꼭 있어야 합니다.
* **Impulcifer의 sweep으로 녹음한 파일:** sweep은 따로 정하지 않아도 됩니다. 폴더의 스피커 측정 파일과 같은 방법으로 읽으므로, 파일 이름을 스피커 목록으로 바꿔 폴더에 둔 것과 결과가 같습니다.
* **다른 프로그램의 sweep으로 녹음한 파일:** 재생한 sweep의 WAV를 함께 지정하세요(앱에서는 '다른 프로그램의 스윕 파일' 스위치를 켜고 고릅니다, CLI는 `--brir_recording_sweep`). 로그 sweep이어야 합니다. 캡처한 파일이어도 되고, 앞뒤의 무음은 알아서 잘라냅니다. Impulcifer는 그 sweep으로 녹음에서 sweep의 자리를 찾고 응답을 풉니다. sweep 사이의 간격이 일정하지 않아도 됩니다.
* 찾은 sweep의 개수가 적어 준 순서의 개수와 다르면 처리를 멈추고, 찾은 개수와 시각을 알려 줍니다. 앱은 녹음 파일(과 sweep 파일)을 고르는 즉시 녹음에서 sweep을 찾아, 스피커 순서 칸 아래에 sweep마다 번호와 시작 시각, 스피커 선택 칸을 보여 줍니다. 거기서 스피커를 고르면 순서 칸이 그대로 채워지고, 개수가 맞지 않으면 처리를 시작하기 전에 알려 줍니다.
* 헤드폰 녹음과 테스트 신호 설정은 이 sweep과 무관합니다. `headphones.wav`를 Impulcifer로 녹음했다면 테스트 신호는 그 녹음에 맞게 두세요. 앱은 다른 프로그램의 sweep을 쓸 때 테스트 신호 칸을 폴더의 헤드폰·룸 녹음을 읽을 때만 보여 주고, 둘 다 읽지 않으면 숨깁니다.
* 서브우퍼(`LFE`, `LFE2`)의 응답은 채널 순서 파일의 LFE 트랙이 됩니다. 스피커와 같은 헤드폰 보정과 레벨을 받지만, 스피커의 룸 보정과 가상 베이스, 스피커 사이의 정렬은 받지 않습니다. 룸 측정에 서브우퍼가 있으면 그것으로 보정합니다(위의 [서브우퍼와 LFE 트랙](#서브우퍼와-lfe-트랙)).

세부 규칙은 [단일 녹음 파일 문서](docs/rust/SINGLE_RECORDING.md)에, 결정 근거는 ADR 0016에 있습니다.

## 출력 파일

처리가 끝나면 측정 폴더에 다음 파일이 생깁니다.

* **`hesuvi.wav`:** HeSuVi(Equalizer APO)용 BRIR입니다.
* **`hrir.wav`:** 스피커 순서대로 늘어놓은 BRIR입니다.
* **`atmos_9.1.wav`, `atmos_9.1.4.wav`, `atmos_9.1.6.wav`, `nhk_22.2.wav`, `auro_13.1.wav`, `atmos_24.1.10.wav`, `dtsx_30.2.wav`:** 측정한 스피커가 Dolby Atmos 9.1·9.1.4·9.1.6, NHK 22.2, Auro-3D 13.1, Dolby Atmos 24.1.10, DTS:X Pro 30.2의 채널을 모두 측정했으면, 같은 BRIR을 그 포맷의 공식 채널 순서로 한 번 더 저장합니다. 9.1 계열에서는 빠짐없이 측정한 가장 큰 배치 하나만 씁니다(9.1.6을 측정하면 `atmos_9.1.6.wav`만 생깁니다). 채널마다 왼쪽 귀, 오른쪽 귀 트랙이고 LFE 자리는 기본으로 무음입니다(`--lfe_mode`로 채울 수 있고, 서브우퍼를 귀에서 쟀으면 그 측정을 씁니다). 9.1.6은 Apple과 AWS MediaConvert가 쓰는 교환 순서이고, 9.1과 9.1.4는 그 순서에서 없는 채널을 뺀 순서입니다. 22.2는 SMPTE ST 2036-2, Auro는 Auro의 WAV 백서, DTS는 ETSI TS 103 491 표 B-5의 순서입니다. Dolby는 9.1.6보다 큰 배치의 순서를 공개하지 않아서, 24.1.10 파일은 9.1.6 교환 순서 뒤에 Dolby 설치 지침의 나열 순서를 붙인 Impulcifer의 순서를 씁니다. `README.md`에 파일마다 채널과 스피커 코드의 대응표가 적힙니다.
* **`brir.sofa`, `brir-no-headphone-eq.sofa`, `headphone-eq.wav`:** `--sofa`를 주면 `hrir.wav`와 같은 BRIR을 SOFA 파일(SimpleFreeFieldHRIR)로도 저장합니다. libmysofa를 쓰는 재생기, 3D Tune-In, Steam Audio처럼 SOFA를 읽는 재생기에서 쓸 수 있습니다. 스피커마다 측정이 하나씩 들어가고, 위치는 슬롯의 공칭 방향과 거리 2 m입니다. LFE는 들어가지 않습니다. `--sofa_split_headphone_eq`를 함께 주면 헤드폰 보정을 뺀 `brir-no-headphone-eq.sofa`와 헤드폰 EQ(`headphone-eq.wav`, 32비트 부동소수점, 1번 트랙이 왼쪽 귀, 2번 트랙이 오른쪽 귀)도 저장합니다. 재생기에서 헤드폰 EQ를 따로 걸려면 이 두 파일을 쓰십시오(ADR 0019).
* **`responses.wav`, `headphone-responses.wav`, `room-responses.wav`:** 처리 중간의 임펄스 응답입니다.
* **`README.md`:** 출력 샘플레이트, 적용한 정규화 게인, 스피커·귀별 PNR·ITD·RT60, 반사음 레벨을 적은 요약입니다. 양 귀 도착 시차 절에는 스피커마다 측정한 시차와 구형 머리 모델의 값, 보정 뒤의 값, 머리 회전 추정, 센터 자리의 공통 오프셋, 120 Hz 아래 좌우 레벨 차(입력 체인 불균형)가 있고, 헤드폰 보정을 켰으면 헤드폰 녹음의 좌우 차와 최종 BRIR의 예상 좌우 차도 적습니다(ADR 0014). 같은 내용을 앱의 작업 화면에서도 표로 표시합니다.
* **`plots/`:** 헤드폰 보정 그래프와 결과 그래프입니다. `--plot`을 주면 스피커·귀별 응답 그래프와 양이 레벨차(ILD)·위상차(IPD)·IACC 그래프 등을 더 저장합니다(데모에서는 모두 55장).

스피커 하나는 왼쪽 귀·오른쪽 귀 트랙 두 개로 저장됩니다. 몇 번째 트랙이 어느 스피커의 소리를 어느 귀로 보내는지는 [채널 순서 문서](docs/brir-channel-order.md)에 정리했습니다.

뒤쪽의 무음 확장 채널은 자동으로 뺍니다. `hesuvi.wav`의 앞 14채널과 `hrir.wav`의 앞 16채널은 항상 남기고, 그 뒤로는 마지막 유효 스피커까지 남깁니다. 그래서 와이드·상단 스피커가 없는 일반 측정은 각각 14채널, 16채널로 저장됩니다. 중간의 빈자리와 한쪽 귀에만 응답이 있는 스피커는 그대로 두고, 전체 샘플이 정확히 0인 뒤쪽 스피커 쌍만 뺍니다. FL·FR만 측정해도 `hesuvi.wav`의 앞 14채널을 남기는 까닭은 Equalizer APO가 모자란 IR 채널을 처음부터 반복해 적용하기 때문입니다. 이 채널들을 빼면 다른 스피커에 엉뚱한 응답이 적용됩니다. 근거는 [채널 호환성 분석](docs/silent-channel-compatibility.md)에 있습니다.

'중간 무음 채널도 제거'(`--remove_silent_channels`, 기본값 꺼짐)를 켜면 개별 무음 채널까지 빼므로, FL·FR만 있는 출력은 4채널이 됩니다. 이렇게 만든 파일은 채널 위치가 바뀌어 HeSuVi 등에서 쓸 수 없을 수 있습니다. 줄인 WAV 안에는 남은 채널 이름을 기록해 두므로 출력 복원에서 원래 배치로 되돌릴 수 있습니다. 다만 오디오 편집기로 이 정보를 지우면 원래 배치로 되돌릴 수 없습니다.

출력 복원은 남아 있는 출력만으로 빠진 형식을 다시 만듭니다. `Hangloose` 폴더의 스피커별 WAV만 남았다면 정해진 채널 순서로 `hrir.wav`와 `hesuvi.wav`를 모두 다시 만들고, 둘 중 하나만 남았다면 나머지 하나를 만듭니다. `hrir.wav`나 `hesuvi.wav`에서 스피커별 Hangloose 파일을 함께 만들 수도 있습니다. 위의 포맷별 파일도 원본으로 읽으므로 `nhk_22.2.wav` 하나만 남아도 `hrir.wav`와 `hesuvi.wav`를 다시 만들고, 복원한 스피커가 다른 포맷을 모두 덮으면 그 포맷의 파일도 만듭니다. 원본이 여럿이면 표본 하나까지 같은지 확인합니다. 출력 폴더, 그 안의 `Hangloose` 폴더, 분할 WAV가 바로 들어 있는 폴더 중 어느 것을 골라도 되고, 이미 있는 파일은 건드리지 않고 빠진 파일만 만듭니다.

## CLI 옵션

### 입력과 파일

| 옵션 | 기본값 | 설명 |
| --- | --- | --- |
| `--dir_path PATH` | 필수 | 측정 파일을 읽고 결과를 저장할 폴더입니다. |
| `--test_signal VALUE` | 자동 감지 (`test.wav` → 녹음 분석 → 내장 `default`) | 측정에 쓴 sweep WAV, TrueHD/MLP 파일, 미리 정한 이름, `auto`(녹음에서 sweep 파라미터 자동 복원) 또는 `generate:<길이>s@<샘플레이트>`(예: `generate:6.15s@48000`, 파라미터로 직접 생성)입니다. |
| `--room_target PATH` | `dir_path/room-target.csv` | 룸 보정 목표 응답 CSV입니다. 파일이 없으면 평탄한 목표를 씁니다. |
| `--room_mic_calibration PATH` | `dir_path/room-mic-calibration.csv`, 없으면 `.txt` | 룸 측정 마이크 보정 파일입니다. |
| `--room_measurement_file PATH` | 없음 | 폴더의 `room-*.wav` 대신 쓸 REW 측정 파일(`.mdat`)이나 Dirac Live 프로젝트(`.liveproject`)입니다. |
| `--room_measurement_map MAP` | `auto` | 측정 파일의 어느 측정을 어느 스피커와 귀 위치에 쓸지 정합니다. REW는 측정 순번(`FL.left=1,FL.right=2`), Dirac Live는 `스피커 번호@위치`(`FL=1@1,FR=2@1`, 두 귀 위치에 같은 측정)입니다. 서브우퍼의 자리는 `LFE`, `LFE2`입니다(`LFE=12@1`). 비우거나 `auto`면 이름에서 정합니다. |
| `--brir_measurement_file PATH` | 없음 | 폴더의 스피커 측정 파일 대신 쓸 REW 측정 파일(`.mdat`)이나 Dirac Live 프로젝트(`.liveproject`)입니다. |
| `--brir_measurement_map MAP` | `auto` | 측정 파일의 어느 측정을 어느 스피커의 어느 귀에 쓸지 정합니다. 항목 하나가 귀 하나입니다(REW는 `FL.left=1,FL.right=2`, Dirac Live는 `FL.left=1@1,FL.right=1@2`). 비우거나 `auto`면 이름에서 정합니다. |
| `--brir_recording_file PATH` | 없음 | 폴더의 스피커 측정 파일 대신 쓸, 모든 스피커의 sweep을 이어 녹음한 WAV입니다. `--brir_measurement_file`과 함께 쓸 수 없습니다. |
| `--brir_recording_speakers LIST` | 없음 | 녹음에 든 sweep의 순서입니다(`FL,FC,FR,LFE,X`). `X`는 건너뛸 sweep, `LFE`·`LFE2`는 서브우퍼입니다. `--brir_recording_file`을 주면 꼭 있어야 합니다. |
| `--brir_recording_sweep PATH` | 없음 | 그 녹음에 재생한 sweep의 WAV입니다(Dirac Live나 REW의 로그 sweep). 비우면 `--test_signal`의 sweep으로 녹음한 것으로 보고 폴더 녹음과 같은 방법으로 읽습니다. |
| `--headphone_measurement_file PATH` | 없음 | `headphones.wav` 대신 쓸 REW 측정 파일이나 Dirac Live 프로젝트입니다. |
| `--headphone_measurement_map MAP` | `auto` | 왼쪽 귀에서 잰 왼쪽 이어컵과 오른쪽 귀에서 잰 오른쪽 이어컵의 측정입니다(`left=1,right=2`). 비우거나 `auto`면 이름에서 정합니다. |
| `--headphone_compensation_file PATH` | `dir_path/headphones.wav` | 헤드폰 보정 측정 WAV입니다. 폴더를 주면 흔히 쓰는 파일 이름을 찾아봅니다. 테스트 신호와 다른 sweep으로 녹음한 파일이면 작업이 테스트 신호가 헤드폰 녹음과 맞지 않는다는 오류로 멈춥니다. |
| `--headphone_files PATH` | 없음 | 헤드폰 보정에 평균해 쓸 헤드폰 녹음입니다. 파일마다 한 번씩 쓰고, 두 개 이상이면 녹음마다 왼쪽 귀 100 Hz–10 kHz를 0 dB로 맞춘 뒤 크기를 파워로 평균합니다. 경로는 `dir_path` 기준이거나 절대 경로입니다. 파일이 하나면 `--headphone_compensation_file`과 같습니다. `--headphone_compensation_file`, `--headphone_measurement_file`과 함께 쓸 수 없습니다. |
| `--fs HZ` | 측정 신호의 샘플레이트 | 출력 샘플레이트입니다. 지정하면 결과를 그 샘플레이트로 맞춥니다. |

`--test_signal`에는 다음 약칭을 쓸 수 있습니다.

| 값 | 의미 |
| --- | --- |
| `auto` | 폴더의 `test.wav` → 녹음 파일 분석(sweep 길이 그리드 복원) → 내장 기본 순으로 찾습니다. 지정하지 않았을 때와 같습니다. |
| `generate:<길이>s@<fs>` | 파라미터로 sweep을 직접 만듭니다. 길이는 생성기 그리드에 맞춰집니다. |
| `default`, `1`, `sweep`, `2` | 내장 기본 sweep WAV입니다. |
| `stereo`, `3` | `FL,FR` 스테레오 분절 sweep입니다. |
| `mono-left`, `4` | `FL` 모노 분절 sweep입니다. |
| `left`, `5` | `FL` 스테레오 분절 sweep입니다. |
| `right`, `6` | `FR` 스테레오 분절 sweep입니다. |

sweep 파일을 따로 준비하지 않아도 됩니다. 녹음 화면은 기본으로 sweep을 즉석에서 만들어 재생하고(내장 파일과 같은 신호), 설정을 바꿔 녹음하면 `test.wav`를 녹음 폴더에 저장해 처리 때 그대로 씁니다.

### 보정과 목표 응답

| 옵션 | 기본값 | 설명 |
| --- | --- | --- |
| `--channel_balance VALUE` | 사용 안 함 | 좌우 레벨이나 응답 차이를 보정합니다. `trend`, `left`, `right`, `avg`, `min`, `mids` 또는 dB 값을 받습니다. |
| `--itd_mode off\|symmetric\|model` | `off` | 양 귀 도착 시차(ITD)의 보정입니다. `off`는 녹음대로 두고 보고서만 씁니다. `symmetric`은 센터 자리의 공통 오프셋을 뺀 뒤 거울 쌍(FL/FR, SL/SR 등)의 시차를 둘의 평균으로 맞추고 센터는 0으로 둡니다. 녹음 중에 머리가 돌아간 것과 한쪽 마이크가 더 깊이 꽂힌 것을 없앱니다. `model`은 구형 머리 모델의 값을 목표로 합니다. 보정은 한 귀 전체를 소수 샘플만큼 늦추는 것이고 앞당기지 않습니다(ADR 0014). |
| `--head_radius CM` | 추정 | 구형 머리 모델의 반지름(5~15 cm)입니다. 비우면 가장 옆에 있는 거울 쌍의 시차에서 추정합니다. 보고서의 모델 값과 머리 회전 추정에도 쓰입니다. |
| `--decay VALUE` | 사용 안 함 | 잔향 꼬리를 줄입니다. `300`처럼 전체 ms 값을 주거나 `FL:500,FC:100`처럼 채널별 ms 값을 줍니다. |
| `--target_level DB` | 사용 안 함 | 좌우 평균 레벨을 지정한 dB로 맞춥니다. 클리핑을 피하려면 보통 음수를 씁니다. |
| `--fr_combination_method average\|conservative` | `average` | 여러 룸 측정 응답을 합치는 방식입니다. |
| `--room_range modes\|schroeder\|extreme\|legacy` | `schroeder` | 룸 보정 범위입니다. `modes`는 룸 모드 공진만 줄이고 저역 밸런스는 그대로 둡니다. `schroeder`는 슈레더 주파수까지 평탄하게 맞추고, 실제 방 EQ로는 메울 수 없는 딥도 메웁니다. `extreme`은 10 kHz까지 넓게 스무딩한 음색 보정을 더합니다. `legacy`는 2.x 동작입니다. `legacy`를 뺀 세 범위는 스피커의 저역 롤오버를 자동으로 찾아 그 아래를 부스트하지 않습니다. `--room_mode eq`에서만 씁니다. 자세한 내용은 `docs/rust/ROOM_CORRECTION.md`에 있습니다. |
| `--room_volume M3` | 50으로 가정 | 슈레더 주파수를 계산할 방 부피(m³)입니다. |
| `--schroeder_freq HZ` | 측정에서 추정 | 슈레더 주파수를 직접 지정합니다. |
| `--room_max_boost DB` | `12` | 스피커·귀별 룸 측정으로 딥을 메울 때 쓰는 최대 부스트입니다. `--room_mode eq`에서만 씁니다. |
| `--room_mode eq\|tuning\|tuning2` | `eq` | 룸 보정 모드입니다. `eq`는 귀 위치마다 주파수 응답을 보정합니다(위의 범위 옵션). `tuning`(가상 룸 튜닝)은 녹음할 때 스피커 신호 경로에 룸 보정 프로세서(SECS 방식)가 있었다면 걸었을 보정을 스피커마다 두 귀에 같게 겁니다. 주파수 응답, 스피커 레벨, 시간 응답을 보정하고 모든 채널을 `--room_tuning_delay`만큼 늦춥니다. 보정의 기준은 룸 측정 지점이므로, 결과 BRIR의 저역 잔향(EDT)이나 초과 군지연이 줄어든다는 뜻은 아닙니다(데모에서는 둘 다 늘었습니다). 귀 위치 룸 측정(`room-<스피커>-left.wav`, `room-<스피커>-right.wav`)을 쓰고 `room.wav`는 쓰지 않습니다. 결정 근거는 ADR 0005입니다. `tuning2`(가상 룸 튜닝 2)는 SECS 2(스피커 갤러리)의 채널 보정을 스피커마다 두 귀에 같게 겁니다. 스피커 앞의 PEQ와 FIR이 저역 주파수 응답과, 필터 지연 안에서 방의 저역 시간 응답 일부를 보정하고, 스피커 레벨을 가장 작은 스피커에 맞춥니다. MIMO를 켜면 다른 스피커가 저역 서포트를 더해 귀에 남는 늦은 저음을 줄입니다. 같은 귀 위치 룸 측정을 쓰고, 결정 근거는 ADR 0008입니다. |
| `--room_tuning_delay MS\|auto` | `10` | 튜닝 지연(2~20 ms)입니다. `auto`는 SECS와 같은 기준으로 2~10 ms 가운데 하나를 골라 모든 채널에 씁니다. |
| `--room_tuning_phase_limit off\|schroeder\|full\|HZ` | `full` | 시간 응답 보정의 상한입니다. `off`는 주파수 응답과 레벨만 보정하고 지연을 더하지 않습니다. `schroeder`는 슈레더 주파수(최대 300 Hz)까지, 숫자는 그 주파수(300~20000 Hz)까지 보정합니다. |
| `--room_tuning_max_boost DB` | `6` | 가상 룸 튜닝의 최대 부스트(0~12 dB)입니다. |
| `--room_tuning_curtain HZ` | `300` | 정밀 보정의 상한(100~5000 Hz)입니다. 그 위 한 옥타브에 걸쳐 풀리고, 더 위로는 넓은 음색 보정만 합니다. |
| `--room_tuning_level_match true\|false` | `true` | 청취 위치에서 스피커 레벨을 맞춥니다. `tuning`은 ±6 dB 안에서 중앙값에, `tuning2`는 SECS 2처럼 가장 작은 스피커에 맞춥니다. |
| `--room_tuning2_mode zero\|mixed\|linear\|long\|MS` | `mixed` | 가상 룸 튜닝 2의 필터 구조와 지연입니다. `zero`는 PEQ만 쓰고 지연이 없습니다. `mixed`는 8 ms, `linear`는 28 ms, `long`은 200 ms이고, 숫자(30~200)는 그 지연의 초고지연 모드입니다. 지연이 길수록 저역 시간 응답을 더 많이 보정하고 출력도 그만큼 늦게 시작합니다. |
| `--room_tuning2_max_boost DB` | `10` | 가상 룸 튜닝 2의 최대 부스트(0~10 dB)입니다. |
| `--room_tuning2_low HZ` | `20` | 가상 룸 튜닝 2 보정 대역의 아래 끝(10~200 Hz)입니다. |
| `--room_tuning2_high HZ\|auto` | `auto` | 보정 대역의 위 끝(100~20000 Hz)입니다. `auto`는 `--schroeder_freq`나 `--room_volume`로 구한 슈레더 주파수(최대 500 Hz)이고, 둘 다 없으면 500 Hz입니다. |
| `--room_tuning2_mimo true\|false` | `false` | MIMO 서포트를 더합니다. 다른 스피커가 각 스피커의 저역 신호를 함께 내서, 처음 60 ms 뒤 귀에 남는 저음을 줄입니다. 어느 대역도 나빠지지 않게 검사하며, 나빠지면 그 스피커는 MIMO를 쓰지 않습니다. |
| `--room_tuning2_fsiso HZ` | `150` | MIMO 서포트의 위 끝(50~150 Hz)입니다. |
| `--room_tuning2_mimo_low HZ\|auto` | `auto` | MIMO 서포트의 아래 끝(15~150 Hz)입니다. `auto`는 스피커마다 측정에서 찾습니다. |
| `--room_tuning2_dip_limit true\|false` | `false` | 1옥타브 포락선보다 깊은 딥은 부스트를 제한합니다. 포락선 아래 2 dB까지는 그대로 채우고 그보다 깊은 부분은 절반만 채우며, 채우는 양은 모두 6 dB를 넘지 않습니다. 제한한 딥은 결과 폴더의 README에 적습니다. |
| `--room_tuning2_low_protect true\|false` | `false` | 스피커마다 측정에서 저역 롤오프(200~1000 Hz 레벨보다 10 dB 낮아지는 주파수)를 찾아, 그 아래에서는 설계 곡선을 부스트하지 않고 그 위 한 옥타브에서 최대 부스트까지 서서히 허용합니다. FIR 모드에서는 롤오프 아래의 PEQ 중심을 부스트하지 않게 하고, PEQ와 FIR의 실제 응답이 롤오프 아래에서 +0.5 dB를 넘지 않도록 밴드를 줄이거나 보호 컷을 더하며, FIR의 DC 이득도 바로잡습니다. `zero` 모드는 PEQ 중심만 제한합니다. 20 Hz까지 롤오프가 없는 스피커는 바꾸지 않습니다. |
| `--room_tuning2_bands LO-HI[,LO-HI...]` | 없음 | 기본 보정 구간 밖에 최대 네 구간을 더해 크기 보정과 FIR의 위상 보정에 씁니다. 각 구간은 20~20000 Hz 안에서 아래 끝이 위 끝보다 작아야 하고, 겹치거나 맞닿는 구간은 합칩니다. 예: `1000-3000,6000-9000`. |
| `--room_tuning2_lf_align true\|false` | `false` | 200 Hz 아래에서 스피커의 총 군지연을 3~6 kHz 도착에 맞춰, 저음이 고음과 함께 도착하게 합니다. 스피커 롤오프 아래에서는 롤오프의 최소 위상 지연을 그대로 두고, 맞춤이 온전히 걸리는 대역에서는 앞당기는 양이 1.5주기까지입니다. FIR이 없는 `zero` 모드에서는 바꾸는 것이 없습니다. |
| `--room_tuning2_mode_decay true\|false` | `false` | 160 Hz 이하에서 200~500 Hz 감쇠의 1.5배보다 오래 울리는 모드에 극을 바꾸는 PEQ 컷을 최대 넷 넣어 더 빨리 잦아들게 합니다. 모든 튜닝 2 모드에서 작동하고, 넣은 컷은 결과 README에 적습니다. |
| `--room_tuning2_hf_phase true\|false` | `false` | FIR이 보정 구간 위에 남기는 고정 위상 회전을 그 위 최대 세 옥타브(나이퀴스트의 90%까지)에서 지연을 늘리는 쪽으로만 되감아, 그보다 높은 대역의 위상을 순수 지연에 맞춥니다. 보정 구간 위에 한 옥타브도 남지 않으면 되감지 않습니다. FIR이 없는 `zero` 모드에서는 바꾸는 것이 없습니다. |
| `--room_tuning2_high_basis strict\|lenient` | `strict` | 자동 보정 상한을 엄격한 슈뢰더 추정으로 정하거나, 100~500 Hz의 1/3옥타브 감쇠를 함께 살펴 더 높은 값을 고릅니다. `--schroeder_freq`를 직접 주면 엄격한 값만 씁니다. |
| `--room_tuning2_high_transition 1\|2\|4` | `1` | 자동 상한에 곱해 보정이 전이 구간까지 이어지는 배수를 정합니다. 상한을 숫자로 직접 주면 이 설정과 상한 기준은 적용하지 않습니다. |
| `--room_tuning2_input_hp off\|HZ` | `off` | 모든 스피커 입력에 공통 8차 버터워스 하이패스를 겁니다. 차단 주파수는 10~50 Hz이며, 귀 위치 측정이 없거나 보정하지 않은 스피커에도 적용합니다. |
| `--room_tuning2_mimo_early MS` | `60` | MIMO 서포트가 건드리지 않는 직접음 뒤 초기 구간을 5~60 ms에서 정합니다. |
| `--room_tuning2_mimo_ear_guard true\|false` | `false` | MIMO 가드가 두 귀의 합 대신 귀마다 대역과 꼬리 변화를 검사하고 더 나빠진 귀를 기준으로 서포트 크기를 정합니다. |
| `--specific_limit HZ` | `400` | 스피커·귀별 룸 보정의 상한 주파수입니다. `0`이면 제한을 끕니다. `--room_range legacy`에서만 씁니다. |
| `--generic_limit HZ` | `300` | 공통 룸 보정의 상한 주파수입니다. `0`이면 제한을 끕니다. `--room_range legacy`에서만 씁니다. |
| `--bass_boost DB` | 사용 안 함 | 저역 셸프 부스트입니다. `6`처럼 게인만 주거나(Fc 105 Hz, Q 0.76) `6,150,0.69`처럼 게인, Fc, Q를 줍니다. |
| `--tilt DB_PER_OCT` | `0.0` | 목표 응답 기울기입니다. 양수는 밝게, 음수는 어둡게 맞춥니다. |
| `--no_room_correction` | 룸 보정 켜짐 | 룸 보정을 건너뜁니다. |
| `--no_headphone_compensation` | 헤드폰 보정 켜짐 | 헤드폰 보정을 건너뜁니다. |
| `--no_equalization` | EQ 켜짐 | Custom EQ를 건너뜁니다. |

### 출력과 진단

| 옵션 | 기본값 | 설명 |
| --- | --- | --- |
| `--plot` | 꺼짐 | 처리 그래프를 PNG로 모두 저장합니다. |
| `--interactive_plots` | 꺼짐 | 대화형 HTML 그래프를 `interactive_plots/`에 저장합니다. |
| `--c MS` | `1.0` | IR 앞부분을 자를 때 남길 여유 시간입니다. 단위는 ms입니다. |
| `--head_mode warn\|extend` | `warn` | 머리를 자를 때 피크보다 먼저 도착한 저역이 잘리면 어떻게 할지입니다. `warn`은 변화가 0.5 dB를 넘을 때 경고만 하고, `extend`는 변화가 0.5 dB 안에 들 때까지 모든 스피커의 `--c`를 최대 50 ms까지 늘립니다. 늘린 만큼 재생 지연이 길어집니다. |
| `--jamesdsp` | 꺼짐 | `FL`·`FR`로 만든 `jamesdsp.wav`를 추가로 저장합니다. |
| `--remove_silent_channels` | 꺼짐 | 중간 무음 채널까지 뺍니다. 채널 위치가 바뀌므로 HeSuVi 등과 맞지 않을 수 있습니다. |
| `--hangloose` | 꺼짐 | Hangloose Convolver용 스피커별 스테레오 IR 파일을 저장합니다. |
| `--output_truehd_layouts` | 꺼짐 | TrueHD용 레이아웃 출력을 추가로 저장합니다. |
| `--layout_files auto\|none\|<포맷 목록>` | `auto` | 몰입형 포맷의 공식 채널 순서 파일입니다. `auto`는 채널을 모두 측정한 포맷만 쓰고, `none`은 쓰지 않습니다. 9.1 계열(`9.1`, `9.1.4`, `9.1.6`)은 빠짐없이 측정한 가장 큰 배치 하나만 씁니다. `9.1`, `9.1.4`, `9.1.6`, `13.1`, `22.2`, `24.1.10`, `30.2`를 쉼표로 나열하면 그 포맷은 스피커가 빠져도 쓰고, 빠진 스피커의 트랙은 무음으로 둡니다(`--missing_speakers=neighbor`면 옆 스피커로 채웁니다)(예: 9.1.6 측정에서 9.1.4 파일도 필요하면 `--layout_files=9.1.4`). |
| `--missing_speakers silent\|neighbor` | `silent` | 재지 않은 스피커의 트랙입니다. `silent`는 무음으로 두고, `neighbor`는 같은 쪽·같은 높이에서 방향이 가장 가까운 측정 스피커를 그대로 씁니다. 센터처럼 가운데 자리는 양옆의 대칭 쌍을 1/√2씩 더해 만듭니다. 높이 채널은 귀 높이 스피커로 채우지 않습니다. `hesuvi.wav`와 `hrir.wav`는 2.x 기본 스피커만, 채널 순서 파일은 LFE를 뺀 모든 채널을 채웁니다(ADR 0013). |
| `--lfe_mode none\|center\|all` | `none` | 채널 순서 파일의 LFE 트랙입니다. `none`은 무음, `center`는 FC(없으면 FL·FR 팬텀)를 씁니다. `all`은 측정한 모든 스피커의 120 Hz 아래 저음을 전력 평균해 최소 위상 응답 하나로 만들고, 모든 스피커에 지연 하나를 씁니다. 방향마다 다른 방 모드의 피크와 딥이 고르게 됩니다. 서브우퍼를 `LFE`에 대응한 측정(귓속 측정, 또는 룸 보정을 켰을 때의 룸 측정)이 있으면 이 설정과 관계없이 그 측정을 씁니다. `hesuvi.wav`와 `hrir.wav`에는 LFE 트랙이 없습니다. |
| `--sofa` | 꺼짐 | `hrir.wav`와 같은 BRIR을 `brir.sofa`(SOFA, SimpleFreeFieldHRIR)로도 저장합니다. 스피커마다 측정 하나, 위치는 슬롯의 공칭 방향과 2 m이고 LFE는 빠집니다. |
| `--sofa_split_headphone_eq` | 꺼짐 | `--sofa`와 함께 주면 헤드폰 보정을 뺀 `brir-no-headphone-eq.sofa`와 헤드폰 EQ `headphone-eq.wav`(두 트랙 FIR)도 저장합니다. 헤드폰 보정을 쓰는 작업에서만 저장됩니다. |
| `--info` | 꺼짐 | 버전, 운영체제, CPU 코어 수, 데이터 폴더 등을 출력하고 끝냅니다. |
| `-V`, `--version` | 꺼짐 | 버전을 출력하고 끝냅니다. |

### Virtual Bass

스피커가 내지 못하는 저음을 합성한 저음으로 채웁니다. 크로스오버 아래의 측정 응답은 걸러내고, 모든 스피커가 함께 쓰는 합성 저음을 그 자리에 더합니다.

`auto`와 `manual`은 합성 저음을 룸 보정과 맞춥니다(ADR 0006). 레벨은 크로스오버 위 두 옥타브에서 잰 응답의 중앙값에 맞추고, 룸 EQ가 켜져 있으면 보정한 뒤의 응답으로 잽니다. 크로스오버에서 스피커와 위상이 맞도록 모든 스피커의 합성 저음을 같은 시간만큼 늦춥니다. 룸 보정이 룸 목표(`room-target.csv`)를 쓰면 합성 저음도 그 목표의 저역 모양을 따릅니다.

저음 목표는 `standard`(화면의 '일반')와 `harman`('하만') 가운데 하나를 고릅니다(ADR 0021). `standard`는 위의 동작 그대로입니다. `harman`은 300 Hz 아래 응답을 하만 인룸 스피커 목표의 저음 선반만큼 키웁니다. 하만 인룸 목표는 하만의 청취 실험에서 사람들이 선호한, 방 안에서 잰 스피커 응답이며 20~50 Hz가 300 Hz보다 6.6~6.8 dB 높습니다. 선반은 크로스오버 아래의 합성 저음과 크로스오버 위의 측정 응답에 함께 걸리므로 크로스오버가 어디에 있든 300 Hz 아래 전체가 같은 곡선을 따릅니다. 룸 보정을 켜면 룸 목표의 300 Hz 아래 모양 대신 하만 선반을 쓰므로, 룸 목표가 이미 하만 곡선이면(데모의 `room-target.csv`가 그렇습니다) 결과가 거의 달라지지 않습니다.

| 옵션 | 기본값 | 설명 |
| --- | --- | --- |
| `--vbass` | 꺼짐 | Virtual Bass 합성을 켭니다. |
| `--vbass_mode auto\|manual\|legacy` | `auto` | 크로스오버를 정하는 방식입니다. `auto`는 측정에서 스피커마다 저음이 줄어드는 지점(평탄한 구간보다 6 dB 낮은 곳)을 찾고, 그중 가장 높은 지점의 한 옥타브 위를 크로스오버로 씁니다. 저음이 줄어드는 곳을 찾지 못하면 아무것도 더하지 않습니다. `manual`은 `--vbass_freq`를 씁니다. 스피커의 한계보다 높게 잡으면 그 주파수까지의 측정 저음을 룸 모드째 합성 저음으로 바꿉니다. `legacy`는 2.x 방식입니다. `--vbass_mode` 없이 `--vbass_freq`를 주면 `manual`입니다. |
| `--vbass_target standard\|harman` | `standard` | 저음 목표입니다. `harman`은 300 Hz 아래를 하만 인룸 스피커 목표의 저음 선반에 맞춥니다. `--vbass_mode legacy`와 함께 쓸 수 없습니다. |
| `--vbass_freq HZ` | `250` | `manual`과 `legacy`의 크로스오버 주파수입니다. |
| `--vbass_hp HZ` | `15.0` | 합성한 저역에 적용할 하이패스 주파수입니다. |
| `--vbass_polarity auto\|normal\|invert` | `auto` | 합성한 저역의 극성 처리 방식입니다. |

### 마이크 착용 편차 보정

방향과 상관없는 좌우 마이크 차이(착용 깊이·각도·감도)를 보정합니다. 헤드폰 보정을 같은 마이크로 측정하면 마이크 응답이 그 단계에서 이미 상쇄되므로, **헤드폰 보정이 켜져 있으면 이 보정은 건너뜁니다.** 자세한 내용은 [마이크 착용 편차 보정](docs/README_microphone_deviation_correction.md) 문서에 있습니다.

| 옵션 | 기본값 | 설명 |
| --- | --- | --- |
| `--microphone_deviation_correction` | 꺼짐 | 좌우 마이크 차이를 보정합니다. 헤드폰 보정이 켜져 있으면 건너뜁니다. |
| `--mic_deviation_strength VALUE` | `0.7` | 보정 강도입니다. `0.0`은 보정 없음, `1.0`은 전체 보정입니다. |
| `--mic_deviation_debug_plots` | 꺼짐 | 추정한 좌우 불일치와 귀별 보정량을 `plots/microphone_deviation_v4.png`로 저장합니다. 보정을 실제로 적용했을 때만 저장합니다. |

## CLI 예시

데모 폴더를 처리하고 그래프를 모두 저장합니다.

```bash
impulcifer --dir_path "data/demo" --plot
```

룸 보정과 헤드폰 보정을 끄고 측정 IR만 정리합니다.

```bash
impulcifer --dir_path "measurements" --no_room_correction --no_headphone_compensation
```

Virtual Bass를 켜고(크로스오버는 측정에서 찾음) JamesDSP 출력도 함께 만듭니다.

```bash
impulcifer --dir_path "measurements" --vbass --jamesdsp
```

채널별 decay를 지정합니다.

```bash
impulcifer --dir_path "measurements" --decay "FL:500,FC:100,FR:500"
```

## 알려진 제한

3.x를 쓰기 전에 다음을 알아 두어야 합니다.

* **Intel Mac과 Linux ARM에서는 앱을 쓸 수 없습니다:** 데스크톱 앱은 Windows x64, macOS(Apple Silicon), Linux x86_64용만 있으므로, 그 밖의 플랫폼에서는 `impulcifer_gui`도 쓸 수 없고 PyPI 패키지의 CLI와 Python API만 쓸 수 있습니다.
* **`impulcifer_gui`를 처음 실행할 때는 인터넷에 연결돼 있어야 합니다:** pip 패키지에는 앱이 들어 있지 않고, 처음 실행할 때 GitHub Releases에서 받습니다. 연결할 수 없는 환경에서는 앱을 직접 받아 설치해야 합니다.
* **CustomTkinter 화면을 쓰려면 2.x를 설치해야 합니다:** 3.x 앱에서는 [네이티브 화면](#네이티브-화면)이 그 화면의 배치를 따릅니다.
* **처음 실행할 때 보안 경고가 뜰 수 있습니다:** Windows 설치 파일에는 코드 서명이 없고, macOS 앱은 프로젝트의 자체 서명 인증서로만 서명했고 공증을 받지 않았습니다. 그래서 Windows SmartScreen이나 macOS Gatekeeper가 실행을 막을 수 있습니다. Windows에서는 '추가 정보'를 누른 뒤 '실행'을 누르십시오. macOS에서는 앱을 한 번 연 뒤 시스템 설정 > 개인정보 보호 및 보안에서 '그래도 열기'를 누르십시오.
* **macOS에서는 처음 녹음할 때 마이크 권한을 묻습니다:** 허용하지 않으면 앱에 무음만 들어오고, 녹음 검사가 무음만 녹음됐다고 알립니다. 시스템 설정 > 개인정보 보호 및 보안 > 마이크에서 Impulcifer를 허용한 뒤 앱을 다시 여십시오. 3.9.2부터는 업데이트한 뒤에도 권한이 남습니다(3.9.1에서 올릴 때만 한 번 더 묻습니다).
* **HDMI로 연결한 AV 리시버에는 7.1까지만 sweep을 보낼 수 있습니다:** 컴퓨터의 HDMI 출력은 PCM 오디오를 8채널까지만 보내므로, 7.1.4나 9.1.6처럼 높이 채널이 든 레이아웃은 그 장치로 녹음할 수 없습니다. 고르면 녹음 화면이 9번부터의 스피커는 나오지 않는다고 알려 줍니다. Windows와 macOS가 같습니다. macOS는 장치를 Audio MIDI 설정에 고른 출력 형식의 채널 수로만 보여 주므로, HDMI 출력이 2채널로 설정돼 있으면 거기서 8채널 형식으로 바꿔야 7.1 sweep을 보낼 수 있습니다. 높이 채널까지 한 번에 재려면 출력이 그 레이아웃의 채널 수 이상인 오디오 인터페이스를 앰프나 파워드 스피커에 연결해야 합니다. macOS에서는 Audio MIDI 설정에서 HDMI 출력과 다른 오디오 인터페이스를 묶어 통합 기기(Aggregate Device)를 만드는 방법도 있습니다. 이때 HDMI가 1~8번, 다른 장치가 9번부터이므로 7.1.4 레이아웃의 TFL·TFR·TBL·TBR이 9~12번으로 나가며, 두 장치의 클럭이 다르면 통합 기기 설정에서 드리프트 보정을 켜야 합니다. 통합 기기는 HDMI로 인식되지 않으므로 녹음 화면의 '채널 순서'를 'HDMI'로 고르십시오. 이런 장치가 없다면 높이 스피커를 손닿는 출력에 잠시 연결하고 stereo 레이아웃에서 스피커 이름을 TFL 등으로 바꿔 따로 녹음하십시오.
* **TrueHD(`.mlp`, `.thd`, `.truehd`)를 입력하려면 FFmpeg 4.0 이상이 있어야 합니다:** 3.x는 FFmpeg를 자동으로 설치하지 않으므로 미리 설치해야 합니다(Windows는 `winget install Gyan.FFmpeg`, macOS는 `brew install ffmpeg`, Linux는 `sudo apt install ffmpeg`).

* **Android 앱에는 녹음이 없고, 처리하는 동안 앱을 화면에 두어야 합니다:** 휴대폰으로는 측정하지 않으므로 녹음 메뉴를 넣지 않았습니다. 처리 중에는 뒤로 가기로 앱을 닫을 수 없게 해 두었지만, 최근 앱 목록에서 앱을 밀어 닫거나 시스템이 앱을 정리하면 하던 작업은 사라집니다. TrueHD(`.mlp`, `.thd`, `.truehd`) 입력도 쓸 수 없습니다. Android 앱은 FFmpeg를 실행할 수 없으므로 WAV로 바꿔서 넣어야 합니다. 32비트 기기와 Android 10 이하에는 설치되지 않습니다.

같은 측정을 2.x와 3.x로 처리하면 결과 파일이 비트 단위로 같지 않습니다. 그 차이는 처리 단계마다 2.x 출력과 대조하는 테스트의 허용 오차 안에 있습니다. 원본 Impulcifer와 비교해도 수치 라이브러리와 보정 옵션 차이로 결과가 조금 다를 수 있습니다.

## 소스에서 빌드하고 테스트하기

3.x는 저장소 루트의 Cargo 워크스페이스(`crates/`, `apps/impulcifer-app`)이고, Rust 1.100.0(`rust-toolchain.toml` 고정), edition 2024, Cargo resolver 3을 사용합니다. 구조는 [docs/rust/ARCHITECTURE.md](docs/rust/ARCHITECTURE.md)에 있습니다.

```bash
cargo test --workspace                                    # 전체 테스트
cargo run -p impulcifer-cli --release -- --dir_path data/demo   # CLI
```

앱 패키지는 Tauri CLI(`npm install -g @tauri-apps/cli@^2`)로 `apps/impulcifer-app`에서 만들 수 있습니다. Linux에서 빌드하려면 `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libasound2-dev` 등을 설치해야 하고, 플랫폼별 명령은 [docs/rust/PACKAGING.md](docs/rust/PACKAGING.md)에 있습니다. PyPI 휠 빌드는 [tests/migration/README-python.md](tests/migration/README-python.md)에 적었습니다.

2.x는 저장소 루트의 Python 코드(`impulcifer.py`, `core/`, `gui/` 등)입니다. `pip install -e .`로 설치하고 `pytest tests/`로 테스트할 수 있습니다. Nuitka 단독 실행 파일 빌드는 [빌드 가이드](docs/BUILD_README.md)에 있습니다.

## 추가 문서

* [hrir.wav·hesuvi.wav 채널 순서와 귀 배정](docs/brir-channel-order.md)
* [무음 확장 채널 호환성 분석](docs/silent-channel-compatibility.md)
* [TrueHD/MLP 지원 및 레이아웃 출력](docs/README_TrueHD.md)
* [마이크 착용 편차 보정](docs/README_microphone_deviation_correction.md)
* [2.x와 3.x 측정값 (설치 크기·처리 시간·메모리)](docs/2x-vs-3x.md)
* [2.x와 3.x 비교 측정 (Linux)](docs/rust/perf/2x-vs-3x-linux.md)
* [3.x 출시 전 성능 감사 (Windows)](docs/rust/perf/release.md)
* [3.x 구조](docs/rust/ARCHITECTURE.md)
* [2.x Python 3.14 및 Nuitka 빌드 메모](docs/README_PYTHON314.md)
* [2.x 빌드 가이드 (Nuitka)](docs/BUILD_README.md)

## 라이선스

이 프로젝트는 MIT License를 따릅니다. 전체 문구는 [LICENSE](LICENSE)에 있습니다.

저작권 표기는 `LICENSE`와 같습니다.

* Copyright (c) 2018- Jaakko Pasanen
* Copyright (c) 2024- 115dkk
* Copyright (c) 2025- LionLion123
* Copyright (c) 2025- SDC (DCinside)

가상 룸 튜닝 2는 스피커 갤러리(DCinside)의 SECS 2(GPL-3.0)가 하는 보정을 재현합니다. 구현은 명세와 SECS 2를 블랙박스로 돌린 기준값만 보고 따로 만들었고, SECS 2의 코드는 들어 있지 않습니다. 같은 방식으로 가상 룸 튜닝은 한플의 SECS를 재현합니다.

## 기여와 문의

버그를 찾았거나 고칠 점이 있으면 [이슈 트래커](https://github.com/115dkk/Impulcifer-pip313/issues)에 남겨 주세요.

## 구걸

개발자는 돈이 필요합니다.\
이 프로그램이 좋다고 생각하시면 한 푼만 주십시오...

**지금 모으는 돈:** EV 인증서, 딱 한 번 $359. 개인 BRIR로 헤드폰에서 Dolby Atmos를 듣는 새 앱의 드라이버를 Microsoft 서명으로 내기 위한 비용입니다. 이게 있으면 Secure Boot를 끄지 않고 설치되는 앱을 낼 수 있습니다. (현재 $15 / $359)

**그 앱은 지금 개발 중입니다:** [spatial-audio-softreceiver](https://github.com/115dkk/spatial-audio-softreceiver)

**초과분은 이렇게 씁니다:**

* AI 구독료
* AI 개발사들이 요구하는 하드웨어 키 비용
* 개발자의 집값 대출 상환에 보탬

[GitHub Sponsors](https://github.com/sponsors/115dkk)
