# 실기 측정 기록 (Windows / WASAPI 백엔드)

`impulcifer-sys-win`의 `hardware_probe` 예제로 실제 장치에서 측정한 결과입니다. 정책 결정(exclusive 우선, shared+auto-convert 폴백, 내부 버퍼는 float32이고 exclusive 전송 형식은 3.23.1부터 float32에서 int16까지 찾음)이 실제 장치에서 어떻게 귀결되는지 기록합니다. 새 장치나 새 백엔드 버전을 측정하면 이 문서에 절을 추가합니다.

## 2026-09-07, 개발 머신 (Windows 11 22621, wasapi-rs 0.24.0, 워크스페이스 커밋 a0cce2b + P01)

### 엔드포인트

| 방향 | 이름 | 채널 | mix Hz | 기본 |
|---|---|---:|---:|---|
| Output | 스피커(Steam Streaming Speakers) | 2 | 48000 | |
| Output | CABLE In 16ch(VB-Audio Virtual Cable) | 16 | 48000 | |
| Output | Line(Realphones System-Wide) | 2 | 44100 | |
| Output | 스피커(TOPPING USB DAC) | 2 | 48000 | |
| Output | 스피커(Steam Streaming Microphone) | 2 | 48000 | |
| Output | CABLE Input(VB-Audio Virtual Cable) | 8 | 48000 | 기본 |
| Output | CABLE-B Input(VB-Audio Cable B) | 2 | 48000 | |
| Output | CABLE-A Input(VB-Audio Cable A) | 8 | 48000 | |
| Input | CABLE Output(VB-Audio Virtual Cable) | 16 | 48000 | 기본 |
| Input | CABLE-B Output(VB-Audio Cable B) | 2 | 48000 | |
| Input | 마이크(Steam Streaming Microphone) | 1 | 44100 | |
| Input | CABLE-A Output(VB-Audio Cable A) | 2 | 48000 | |

### 프로브 매트릭스 (44.1/48/96 kHz × 2/8/16ch × exclusive/shared)

- **Exclusive float32는 거의 모든 엔드포인트가 거부했습니다.** `is_supported_exclusive_with_quirks`가 "Could not find a compatible format"을 돌려줍니다. 유일한 예외는 Line(Realphones System-Wide)로 44.1/48/96 kHz 모두 exclusive float32를 그대로 받았습니다. VB-Cable 계열, TOPPING USB DAC, Steam 가상 장치는 전부 거부입니다.
- **Shared + auto-convert는 모든 엔드포인트, 모든 레이트, mix 채널 수 이하의 모든 채널 수에서 지원**으로 판정됐습니다. mix 레이트와 다른 요청(44.1k/96k on 48k 엔진)은 "auto-convert enabled; engine mix format is 48000 Hz" 상세로 지원됩니다.
- 채널 수가 mix format을 넘는 요청은 백엔드가 열기 전에 `UnsupportedFormat`으로 거부합니다(조용한 다운믹스 없음).

전체 표는 `cargo run -p impulcifer-sys-win --example hardware_probe`로 재생성할 수 있습니다.

### 2026-09-08, 독립 녹음으로 확인한 공통 오디오 처리 중 누락

PA05 6차 측정에서는 Rust 재생마다 별도의 Python `sd.InputStream`을 동시에 실행했습니다. 4주기(실제 버퍼 1920프레임) 시험 8에서 두 녹음 모두 소스 `[25920,26400)`의 480프레임을 잃었습니다. 시작 시차를 맞춘 2078890프레임은 비트 단위로 같았고, 제출한 렌더 데이터의 체크섬과 소스 전체의 연속 제출도 확인했습니다. 해당 누락 지점의 캡처 패킷에는 SILENT나 discontinuity 표시가 없었습니다. 이처럼 서로 독립적인 두 녹음에서 같은 소스 구간이 사라졌다면 그 시험의 누락을 Rust 캡처에만 생긴 결함으로 볼 수 없습니다. 하지만 Windows 오디오 엔진과 VB-Cable 중 어느 쪽에서 누락됐는지는 확인하지 못했고, CPU 부하가 원인이라는 증거도 없습니다. 관찰용 녹음이나 정렬 분석이 실패한 다른 시험은 통과로 계산하지 않습니다. 원본과 추적 기록은 `crates/impulcifer-audio-io/tests/bench_support/sixth-p4-08-*`에 보존했습니다.

### 재생 + 캡처 (2스트림 세션)

| 출력 → 입력 | 레이트 | 결과 |
|---|---:|---|
| CABLE-A Input(8ch) ch1 → CABLE-A Output(2ch) | 48000 | **성공.** 두 방향 모두 exclusive 거부 후 shared+auto-convert. 제출 48000 프레임, 드레인 48000, 캡처 96000 프레임. 캡처 ch1 RMS -26.02 dBFS (1초짜리 -20 dBFS 사인을 2초 창에서 재면 -20 -3.01 -3.01 = -26.02 dBFS로 기대값과 일치), ch0 -inf. underrun 1, discontinuity 1(시작 직후), SILENT 패킷 0 |
| CABLE In 16ch ch3 → CABLE-A Output | 48000 | 성공(경로가 다른 케이블이라 캡처는 무음, 정상). underrun 0, discontinuity 1 |
| CABLE In 16ch → CABLE Output(16ch) | 48000, 44100, 96000 | **실패, 환경 문제.** 입력 초기화가 0x8889000A(AUDCLNT_E_DEVICE_IN_USE). 같은 엔드포인트를 sounddevice/PortAudio로 열어도 `Invalid device [-9996]`이므로(2ch auto-convert, 16ch 네이티브 모두) 이 캡처 엔드포인트를 다른 프로세스가 독점 중이거나 VB-Cable 상태 문제입니다. 백엔드 결함이 아닙니다 |

### 결론과 후속

1. **exclusive-first 정책은 이 머신에서 매번 폴백으로 끝납니다.** 비용은 프로브 한 번(밀리초)이라 유지하되, float32 exclusive를 받는 장치가 드물다는 점을 기록합니다. 후속 결정 사항: exclusive에서 int16/int24 전송을 허용할지(측정 무결성상 APO 우회 이득 vs 형식 변환 부담). 3.23.1에서 허용했습니다(아래 2026-11-30 절, issue #328).
2. **shared + auto-convert가 실질 기본 경로**이며 44.1/48/96 kHz 전부 동작합니다. 2.x가 DirectSound에 기대던 이유(레이트 변환)를 WASAPI 안에서 해결했습니다.
3. 시작 직후 underrun/discontinuity 1회는 재생 시작 전 버퍼 프라이밍 순서를 점검할 항목입니다(`audio-io` 세션 패킷 P02에서 "입력 준비 확인 → 출력 시작" 순서와 함께 다룸).
4. 16채널 캡처 엔드포인트가 막힌 원인은 별도로 확인합니다(다른 앱의 독점 점유 여부). 백엔드 코드 변경 없음.

## 2026-10-07, 개발 머신 (Windows 11 22621, wasapi-rs 0.25.0, 3.1.2)

3.1.1에서 wasapi-rs를 0.25.0으로 올린 뒤 3.1.2에서 exclusive probe 진단을 고치면서, 같은 날 같은 머신에서 0.24.0과 0.25.0의 프로브 매트릭스를 연달아 재생성해 비교했습니다.

### 엔드포인트

2026-09-07 표와 견주면 출력에 LG HDR 4K(NVIDIA High Definition Audio, 2ch/48000)가 늘었고, 기본 출력은 스피커(TOPPING USB DAC), 기본 입력은 CABLE Output(16ch)입니다. 그 밖의 엔드포인트는 같습니다.

### 프로브 매트릭스 (44.1/48/96 kHz × 2/8/16ch × exclusive/shared)

- **판정은 0.24.0과 0.25.0이 전부 같습니다.** 114개 항목 중 지원/거부가 바뀐 것은 없고, exclusive float32를 받는 엔드포인트는 여전히 Line(Realphones System-Wide) 하나(44.1/48/96 kHz 전부 verbatim)입니다.
- 바뀐 것은 exclusive의 detail 문구뿐입니다. 거부는 `exclusive float32 format rejected: IsFormatSupported refused every candidate (verbatim, plain WAVEFORMATEX for mono and stereo, each channel mask)`로, 수락은 통과한 후보를 적습니다(`exclusive float32 format accepted verbatim`). 업스트림 헬퍼의 "Could not find a compatible format"은 더 이상 쓰지 않습니다. 장치가 사라지는 등 포맷과 무관한 HRESULT는 이제 probe의 오류로 올라가며, 이 경우는 실기에서 재현하지 않았습니다.
- 0.25.0의 `to_waveformatex`는 평문 WAVEFORMATEX 후보의 서브포맷과 채널 마스크를 보존합니다. 이 머신에는 그 후보만 받는 장치가 없어 판정에 차이가 없습니다.
- 하드웨어 테스트(`cargo test -p impulcifer-sys-win --test hardware -- --ignored`) 3개는 0.24.0과 0.25.0 모두 통과했습니다.

전체 표는 `cargo run -p impulcifer-sys-win --example hardware_probe`로 재생성할 수 있습니다.

## 2026-11-30, 개발 머신 (Windows 11 26300, wasapi-rs 0.25.0, 3.23.1)

issue #328에서 exclusive가 float32만 요청하던 것을 float32, int32, 32비트 그릇의 int24, 3바이트 int24, int16 순서로 바꾼 뒤, 같은 날 같은 머신에서 3.23.0(master 코드)과 3.23.1의 `hardware_probe`를 연달아 돌려 비교했습니다. 엔드포인트는 2026-10-07 표에서 LG HDR 4K가 빠진 것 말고 같습니다.

### 프로브 매트릭스 (44.1/48/96 kHz × 2/8/16ch × exclusive/shared)

| | exclusive 지원 | exclusive 거부 | 오류 | shared 지원 |
|---|---:|---:|---:|---:|
| 3.23.0 | 3 | 51 | 0 | 54 |
| 3.23.1 | 54 | 0 | 0 | 54 |

- 3.23.0에서 exclusive를 받던 것은 Line(Realphones System-Wide)의 float32 하나뿐이었습니다. 3.23.1에서는 모든 항목이 exclusive로 열립니다. VB-Audio 케이블 계열(입력과 출력 모두)은 3바이트 int24(`packed int24`), TOPPING USB DAC와 Steam 가상 장치는 int32, Realphones는 여전히 float32입니다.
- CABLE-A Input 8채널은 기본 마스크(0xff)를 거부하고 7.1 마스크 0x63f를 받습니다. Steam Streaming Microphone 1채널 입력은 마스크 0x4(중앙)로 받습니다.
- shared 줄 54개는 두 판에서 글자까지 같습니다.

### 재생 + 캡처

`hardware_probe --play`(1 kHz, 0.1 진폭, 1초, 2초 창. 기대값 -26.02 dBFS):

| 쌍 | 판 | 출력 / 입력 | 재생 채널 RMS | 다른 채널 | underrun | discontinuity |
|---|---|---|---:|---:|---:|---:|
| CABLE-A Input 8ch ch1 → CABLE-A Output 2ch | 3.23.0 | shared / shared | -26.19 dBFS | -56.34 dBFS | 0 | 1 |
| CABLE-A Input 8ch ch1 → CABLE-A Output 2ch | 3.23.1 | exclusive packed int24 / exclusive packed int24 | -26.02 dBFS | -inf | 0 | 0 |
| CABLE-B Input 2ch → CABLE-B Output 2ch | 3.23.0 | shared / shared | -26.02 dBFS | -inf | 0 | 1 |
| CABLE-B Input 2ch → CABLE-B Output 2ch | 3.23.1 | exclusive packed int24 / exclusive packed int24 | -26.03 dBFS | -inf | 0 | 0 |

int32를 받는 출력에서도 재생과 배수를 확인하려고 기본 출력이 아닌 Steam Streaming Speakers를 exclusive int32로 열어 1초를 재생했습니다(입력 CABLE-B Output, exclusive packed int24). 48000 프레임을 넣고 48000 프레임이 배수됐으며 underrun은 0입니다. 이 장치는 케이블에 이어져 있지 않아 레벨은 재지 않았습니다.

`audio-io`의 하드웨어 테스트(`wasapi_session_virtual_cable`, `virtual_cable_honours_fixed_share_preferences`)는 `auto`와 `exclusive`에서 두 방향 모두 exclusive로 열렸고(오른쪽 -26.009 dBFS, 왼쪽 -inf), 서비스의 `recording_virtual_cable_end_to_end`는 878540 프레임을 녹음해 기본 스윕을 높은 신뢰도로 찾았습니다.

### exclusive 재생에서 고친 두 가지

exclusive로 처음 실제 재생을 돌리면서 VB-Cable에서 두 가지가 드러났고, 둘 다 `play_with_sink`가 exclusive로 재생할 때만 다르게 동작하도록 고쳤습니다(shared 재생은 그대로).

1. **마지막 주기를 붙잡아 재생이 끝나지 않음.** 데이터를 다 넣은 뒤 패딩이 한 주기(480 프레임)에서 줄지 않아, 패딩이 0이 되기를 기다리는 배수 루프가 끝나지 않았습니다(48000 중 47520 프레임 배수 후 정지). 이제 데이터 뒤에 무음을 채우고, 패딩이 데이터 뒤에 쓴 무음 프레임 수 이하가 되면(데이터가 모두 소비되면) 멈춥니다.
2. **Start 전에 채운 첫 버퍼를 버림.** 앞에 무음이 없는 1초 톤을 보내면 캡처에 46077 프레임만 들어왔습니다. 첫 버퍼 1920 프레임(4주기, 40 ms)이 그 시간만큼 무음으로 바뀌었고 뒤쪽 시간은 밀리지 않았습니다. 이제 exclusive는 Start 전에 버퍼 하나를 무음으로 채우고 데이터를 그 뒤에 보냅니다. 재생이 40 ms 늦어지는 셈이며 shared의 엔진 버퍼(4주기)와 같은 크기입니다. 고친 뒤 앞뒤 무음 없이 보낸 톤도 47997 프레임(에너지 비 1.0000)으로 들어왔습니다.

### 다른 앱이 장치를 쓰고 있을 때

CABLE-B Input에서 shared 스트림이 무음을 재생하는 동안 같은 엔드포인트를 exclusive로 열면, Windows 기본 설정(장치 속성 고급 탭의 '단독 모드 응용 프로그램에 우선 순위 제공')에서는 exclusive가 열리고 shared 스트림이 `AUDCLNT_E_DEVICE_INVALIDATED`(0x88890004)로 끊깁니다. 그 설정을 끄면 exclusive가 `AUDCLNT_E_DEVICE_IN_USE`로, '응용 프로그램이 이 장치를 단독 모드로 사용 허용'을 끄면 `AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED`로 거부되는데, 이 둘은 `ExclusiveUnavailable`이 되어 `auto`가 shared로 다시 엽니다. 이 머신의 소리 설정은 바꾸지 않았으므로 이 두 거부는 실기가 아니라 단위 테스트로 확인했습니다.
