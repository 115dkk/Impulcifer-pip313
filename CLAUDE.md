# CLAUDE.md

Impulcifer-py313 프로젝트에서 Claude Code가 작업할 때 참조하는 프로젝트 지침서.

## 프로젝트 개요

Impulcifer-py313은 HRIR(Head-Related Impulse Response)을 측정하고 헤드폰용 바이노럴 BRIR을 생성하는 오디오 DSP 도구다. 원본 Jaakko Pasanen의 Impulcifer를 Python 3.13/3.14 환경에 맞게 포크한 버전이며, CustomTkinter 기반의 Modern GUI, 다국어 지원(9개 언어), free-threaded 병렬 처리 최적화 등이 추가되어 있다.

핵심 기능은 sweep 신호로 녹음한 임펄스 응답 파일들을 처리하여 HeSuVi 등에서 사용 가능한 BRIR WAV 파일을 생성하는 것이다. 이 과정에서 룸 보정, 헤드폰 보상, EQ, virtual bass 등의 DSP 처리가 적용된다.

## 아키텍처

```
gui_main.py              ← 런처 엔트리포인트 (standalone 빌드 대상). 기본 프론트엔드는
                            WebView(2.10+). --frontend=webview|ctk 인자 >
                            settings.json의 frontend 키 > 기본 webview 순으로 결정,
                            WebView 스택 불가 시 CTk 자동 폴백
impulcifer_webview.py     ← WebView 프론트엔드 (Windows=edgechromium / macOS=cocoa /
                            Linux=gtk 강제 맵; webview-backend-validation.yml이
                            3-플랫폼 실기 검증; pip에서는 선택적 [webview] extra,
                            Linux는 pywebview[gtk]+시스템 WebKit2GTK 필요)
application/
  impulcifer_service.py   ← Tk 비종속 JSON-safe application service (job 모델,
                            ProcessingConfig 전체 표면 검증, UI 설정/시스템 정보)
webview_ui/               ← WebView HTML/CSS/JS (Pulse Studio 디자인, i18n 문자열은
                            bootstrap 응답으로 주입; webview-gallery CI가 렌더 검증)
impulcifer.py             ← CLI 엔트리 + main() 래퍼 (버전 계산, create_cli;
                            DSP 스테이지 헬퍼·cancellation은 core로 이동했고
                            하위 호환 재export만 유지 — 이슈 #138 C1)
core/
  hrir.py                 ← HRIR 클래스 (Phase 1: ~1150줄, plotting은 plotting/으로 이동)
  impulse_response.py     ← 임펄스 응답 단위 처리 (Phase 1: ~534줄)
  impulse_response_estimator.py  ← sweep → IR 변환
  room_correction.py      ← 룸 보정
  virtual_bass.py         ← 가상 저음 확장
  microphone_deviation_correction.py  ← 마이크 편차 보정
  recorder.py             ← 녹음/재생
  utils.py                ← audio_io/font_setup/plotting_utils + ffmpeg 심볼 재export 셸 (audit #115-8)
  audio_io.py             ← WAV I/O + DSP 프리미티브 (magnitude_response 등, audit #115-8 분리)
  font_setup.py           ← matplotlib 한글 폰트 설정 (audit #115-8 분리)
  plotting_utils.py       ← 플롯/PNG 헬퍼 (audit #115-8 분리)
  ffmpeg_discovery.py     ← FFmpeg 검색/설치 + lazy 초기화 globals (audit #115-9 분리)
  audio_truehd.py         ← TrueHD/MLP 디코드 + read_audio (audit #115-9 분리)
  constants.py            ← 스피커 이름/딜레이/speaker_side()/스윕 기본 파라미터 등
                            임포트 경량 상수 (bootstrap이 직접 참조)
  sweep_signal.py         ← 즉석 스윕 시퀀스 생성 (SweepSpec/SweepPlayback,
                            test.wav 사이드카; 같은 머신의 파일 재생과 비트 동일,
                            번들 WAV 대비 1 float32 ULP 이내[플랫폼 libm] — 2.11)
  sweep_detection.py      ← 녹음에서 스윕 파라미터 복원 (M-그리드 스냅 자동 감지 — 2.11)
  pipeline.py             ← ProcessingConfig + BRIRPipeline (stage table 기반
                            오케스트레이터, 이슈 #138 C1에서 run() 분할)
  pipeline_stages.py      ← DSP 스테이지 헬퍼 7종 (이슈 #138 C1에서
                            impulcifer.py로부터 이동)
  cancellation.py         ← 협조적 취소 (ContextVar + cancellation_scope +
                            check_cancelled, 이슈 #138 C1에서 분리)
  cli_builder.py          ← argparse 자동 생성기 (Phase 3)
  plotting/               ← HRIRPlotter / ImpulseResponsePlotter mixin (Phase 1)
  parallel_workers.py     ← ProcessPoolExecutor 워커 (경량 모듈)
  parallel_processing.py  ← free-threaded 병렬 처리
  parallel_utils.py       ← 병렬 처리 유틸리티
gui/
  modern_gui.py           ← CustomTkinter GUI (~295줄, tabs/로 분리됨. 버전 2 동안
                            유지보수+기능추가 지속, 버전 3부터는 레거시 GUI처럼
                            동결 유지[패치 없음] — 제거 아님)
  tabs/                   ← Recorder / Impulcifer / Settings / Info 탭
  legacy_gui.py           ← 구버전 Tkinter GUI (deprecated, 신규 작업 금지,
                            버전 3에서 제거 예정)
autoeq/                   ← 벤더링된 AutoEQ (PR #63에서 in-tree 전환)
  frequency_response.py   ← 주파수 응답 처리 핵심
i18n/
  localization.py         ← 다국어 관리
  locales/*.json          ← 번역 파일 (en, ko, ja, de, es, fr, ru, zh_CN, zh_TW)
docs/adr/                 ← 아키텍처 결정 기록(ADR). 구조 변경/감사 제안 전
                            반드시 확인할 것 — 0001: CTk 네이티브 GUI를
                            서비스 계층으로 단일화하는 제안(감사 C2류)은
                            기각됨("네이티브는 네이티브답게"); 재제안 금지
infra/
  logger.py               ← 통합 로거 (GUI 콜백 지원)
  environment.py          ← 런타임 환경 감지 정본 (standalone 프로브,
                            get_install_kind, normalized_platform — 이슈 #138
                            C3에서 4개 프로브·6개 래더를 단일화)
  resource_helper.py      ← 리소스 경로 헬퍼
  version.py              ← 경량 버전 해석 정본 (DSP 임포트 없음 — bootstrap/impulcifer 공용)
  _build_info.py          ← 빌드 시 생성되는 버전/타입 마커
updater/
  update_checker.py       ← GitHub 릴리스 기반 업데이트 확인
  updater_core.py         ← 하위 호환 re-export 셸(이슈 #87 Phase 5에서 분리 완료,
                            ~58줄). 기존 import 경로를 유지하기 위해 아래 모듈들을
                            다시 export한다. 신규 코드는 아래 실제 모듈을 직접 import.
  environment.py          ← infra/environment.py 재export 셸 (이슈 #138 C3)
  velopack.py             ← Velopack 업데이터
  legacy.py               ← macOS/Linux 스탠드얼론 인스톨러 업데이트
                            (SHA256SUMS 검증 + AppImage 제자리 교체 — 이슈 #164)
  executors.py            ← UpdateExecutor 계열(업데이트 실행)
```

## 3.x Rust 워크스페이스 (ADR 0002, ADR 0003)

3.x는 Rust 코어 + Tauri 2 셸로 재작성 중이다. 정본은 `docs/rust/ARCHITECTURE.md`와 `docs/adr/0002-rust-tauri-rewrite.md`이며, 조사 근거는 `docs/research/rewrite-stack-2026-09/`에 있다. 2.x Python 트리는 그대로 유지되고(오라클 역할), 저장소 루트의 `Cargo.toml` 워크스페이스에 `crates/*`와 `apps/impulcifer-app`이 추가됐다.

- **IPC 형식은 2.x 그대로, 프론트엔드는 3.x 것이 따로 있다(ADR 0003).** Tauri 커맨드는 `pywebview_api(method, args)` 하나이고 `apps/impulcifer-app/src/bridge.js`가 `window.pywebview.api`를 폴리필한다. 봉투와 잡 모델은 2.x와 같지만 메서드 집합과 응답 모양은 3.x가 소유하므로 더할 수 있다(새 메서드는 `IpcMethod`, 정책 게이트의 `CANONICAL_IPC`, `features.toml`에 함께 등록). 3.x 화면은 `apps/impulcifer-app/ui/`(`frontendDist`)에서만 고친다. `webview_ui/`와 `i18n/locales/`는 2.x 소유라 3.x 작업에서 손대지 않는다.
- **3.x 문자열은 오버레이 카탈로그에 쓴다.** `crates/impulcifer-service/locales/<언어>.json` 아홉 파일이 2.x 카탈로그 위에 겹쳐지고 같은 키는 오버레이가 이긴다. 아홉 파일의 키 집합과 자리표시자는 같아야 하며, 화면이 쓰는 모든 키는 모든 언어에서 풀려야 한다(`cargo test -p impulcifer-service --lib settings`와 `cargo test -p impulcifer-service --test ui_catalog`. 한 명령으로 합치면 `settings` 필터가 `ui_catalog`의 시험까지 걸러 아무것도 돌지 않는다).
- **바닐라 JS는 타입 검사를 받는다.** 페이지·초기화 스크립트·스모크 드라이버는 `// @ts-check`로 시작하고 `apps/impulcifer-app/tsconfig.json`이 전부 포함한다. IPC 표면은 `apps/impulcifer-app/ui/ipc.d.ts`에 선언한다. 로컬 검증은 `apps/impulcifer-app`에서 `npm ci && npm run typecheck && npm run test:contracts`, CI는 `rust.yml`의 `js` 잡이다. TypeScript 소스 파일이나 번들러는 넣지 않는다. 화면 스크립트는 `ui/` 아래 고전 스크립트이고, 브라우저가 페이지에 적힌 순서대로 읽는다. 데스크톱 `index.html`이 열네 개(`core.js`부터 `app.js`까지, 3.21.1), 안드로이드 `android.html`이 그중 `recorder.js`와 `guide.js`를 뺀 열둘에 자기 것 여섯(`chrome.js`, `storage.js`, `chooser.js`, `sheet.js`, `tipsheet.js`, `optionsheet.js`)을 더해 읽는다(3.22.1). 모든 파일이 한 전역 이름공간을 쓰므로 같은 이름을 두 번 선언하지 말고, 최상위에서 바로 실행되는 코드는 앞 파일의 이름만 쓴다. 기능마다 이벤트 연결(`wire`), 언어나 스킨을 바꾼 뒤 다시 표시하기(`render`), BRIR 요청 필드(`addArgs`), 시작할 때 할 일(`boot`, `load`, `ready`), 작업 상태 표시(`job`)를 자기 파일에 두고, 마지막 파일 `app.js`의 `FEATURES` 표가 그 순서를 정한다(3.21.2, 3.22.0). 표의 `root`는 그 기능의 요소 id이고, 그 요소가 페이지에 있을 때만 기능이 돈다. 한 페이지만 읽는 스크립트의 함수는 표에서 화살표 함수 안에 적는다(다른 페이지에는 그 이름이 없다). `wireEvents`, `applyStrings`, `gatherBrirPayload`는 이 표를 도는 짧은 루프이므로 기능의 세부를 다시 그 안에 적지 않는다. 같은 요소의 같은 이벤트에 두 기능이 듣는 경우가 있어(폴더 입력의 테스트 신호 검사와 EQ 검사) 표의 순서는 이벤트 연결 순서이기도 하다. 룸 보정 옵션은 `room.js`의 `ROOM_FIELDS`(요청에 들어가는 설정)와 `ROOM_ROWS`(설정이 아닌 행) 표 하나가 행 표시, 처음 값, 요청 인자, 다시 갱신하는 입력을 모두 정하고, 옵션의 행이 보일 때만 그 값을 보낸다. 새 룸 옵션은 표 한 줄로 넣는다. 작업(녹음, BRIR, 출력 복구, 업데이트)은 모두 `jobs.js`의 `followJob`으로 폴링하고, 서비스 호출은 `callApi`로 감싸 예외도 거절 응답으로 받는다. 갤러리 검사가 화면을 `file://`로 열고 브라우저는 그 출처의 모듈 스크립트를 막으므로 ES 모듈로 바꾸지 않는다. 갤러리 검사는 `t`, `state`, `gatherBrirPayload` 같은 전역 이름을 직접 부른다. 고급 옵션의 켜기·끄기 규칙은 `advanced.js`의 `ADV_RULES` 표 하나를 Stable(`bf-`)과 Studio(`ba-`) 두 폼이 함께 쓰므로, 스킨마다 따로 갱신하는 함수를 다시 만들지 않는다.
- **Windows 릴리스 빌드는 콘솔 창이 없다.** `main.rs`의 `windows_subsystem = "windows"` 속성을 지우지 말 것. `release-3x.yml`이 패킹된 exe의 PE 서브시스템을 검사한다.
- **업데이트 확인은 채널을 따른다.** 정식 설치본은 GitHub `/releases/latest`만 보고, 사전 출시 설치본(버전에 PEP 440 pre 구간)은 릴리스 목록(`/releases?per_page=30`)에서 초안과 `updater-3x-pre` 같은 버전 없는 태그를 건너뛰고 가장 높은 버전을 고른다(`crates/impulcifer-service/src/update/check.rs`). `/releases/latest`는 사전 출시를 절대 돌려주지 않으므로 이 규칙을 되돌리면 alpha 설치본이 다음 alpha를 못 본다.
- **Python 휠에는 오디오 백엔드가 없다.** Python 표면에 녹음 진입점이 없으므로 `crates/impulcifer-python`은 `impulcifer-service`·`impulcifer-cli`를 `default-features = false`로 쓰고(`native-audio` 제외, `NullBackend`), Linux 휠은 `PyO3/maturin-action`의 manylinux_2_28 컨테이너에서 `--auditwheel check`로 빌드해 PyPI에 올린다. 휠 경로에 cpal·`impulcifer-sys-win`이 다시 들어오면 manylinux 검사가 실패한다. pip 사용자의 화면은 `impulcifer_gui`(`crates/impulcifer-python/python/impulcifer/gui.py`)가 같은 버전의 릴리스 앱을 받아(SHA256SUMS.txt 확인, 사용자 캐시) 실행하는 방식으로 제공하므로, 화면이나 녹음을 위해 휠에 앱이나 오디오 백엔드를 넣지 않는다. 이 실행기는 릴리스 자산 이름(`Impulcifer-win-Portable.zip`, `Impulcifer-<버전>-aarch64.app.tar.gz`, `Impulcifer-<버전>-x86_64.AppImage`)에 의존하므로 `release-3x.yml`의 자산 이름을 바꾸면 `gui.py`의 `TARGETS`도 함께 바꿔야 한다.
- **휠 RECORD와 sdist는 스크립트가 맞춘다.** maturin은 RECORD 경로를 CSV로 인용하지 않아 `sweep-seg-FL,FR-...wav` 줄이 깨지고 PyPI가 그런 휠을 거부하므로, `maturin build` 뒤에는 `crates/impulcifer-python/repair_record.py`를 돌린다(워크플로·`verify.py`). pip 빌드는 `build_backend.py`(maturin 훅 + 보정)를 거친다. `impulcifer-service`가 `include_str!`로 읽는 `i18n/locales`는 크레이트 밖이라 `sync_data.py`가 크레이트에 스테이징해야 sdist 최상위에 들어간다. `rust.yml`의 `sdist` 잡이 pip로 sdist를 빌드해 휠 테스트를 돌린다.
- **unsafe는 손수 쓰지 않는다.** 모든 크레이트 루트에 `#![forbid(unsafe_code)]`. `unsafe-budget.toml`의 허용치는 전부 0이며 올리려면 ADR이 필요하다. wasapi-rs의 `WaveFormat::parse`, `Device::from_raw`는 쓰지 않는다. 둘 다 `unsafe fn`이므로(`parse`는 HEnquist/wasapi-rs#65 보고 뒤 0.25.0부터, ADR 0002 7항) `forbid(unsafe_code)`가 컴파일 단계에서 막는다. wasapi를 0.25 미만으로 내리지 말 것. 업스트림에는 그 밖의 이슈를 올리지 않는다.
- **기능 게이트.** 새 기능은 반드시 루트 `features.toml`에 등록하고, `status = "implemented"`로 바꿀 때는 `tests = ["crate-name::test_fn"]`에 실제로 존재하는 검증 테스트를 적는다. `cargo test -p impulcifer-policy`가 누락을 실패로 만든다. 검증 테스트 없는 구현은 머지하지 않는다.
- **룸 보정은 범위를 고른다(ADR 0004).** 3.x 기본 `room_range`는 `schroeder`이고 `legacy`가 2.x와 비트 단위로 같다. 2.x 오라클 골든과 비교하는 테스트는 `ProcessingConfig::oracle_defaults()`(legacy)를 쓴다. 3.x 전용 설정 필드는 `EXTENSION_FIELD_NAMES`, CLI 옵션은 `EXTENSION_OPTIONS`에 둔다. 2.x 패리티 테스트가 `FIELD_NAMES`와 `OPTIONS`를 2.x 데이터클래스·argparse와 그대로 비교하기 때문이다. 수치와 알고리즘의 정본은 `docs/rust/ROOM_CORRECTION.md`다.
- **가상 룸 튜닝은 SECS를 흉내 내는 별도 모드다(ADR 0005).** `room_mode = "tuning"`은 룸 EQ v2의 범위·이득 규칙을 쓰지 않고, 스피커마다 크기와 위상을 함께 담은 FIR 하나를 정렬 단계 뒤·가상 베이스 앞에서 두 귀에 같게 건다. v2 규칙을 섞거나 이퀄라이즈 경로로 거는 제안은 하지 않는다. SECS 소스는 라이선스가 없으므로 워커에게 보여 주지 않고(클린룸), SECS를 블랙박스로 돌린 숫자만 골든으로 둔다(`tests/migration/goldens/room_tuning_secs_*.json`). 이 골든과의 일치가 합격 기준이다.
- **가상 룸 튜닝 2는 SECS 2를 흉내 내는 세 번째 모드다(ADR 0008).** `room_mode = "tuning2"`는 SECS 2(스피커 갤러리, GPL-3.0)의 채널 보정(PEQ + FIR, 다섯 필터 모드)과 선택적 MIMO 서포트를 재현하며, v1·룸 EQ v2의 규칙을 섞지 않는다. 채널 보정은 무지향 귀 위치 측정(자르지 않은 분할 IR)으로, MIMO는 정렬된 귀속 BRIR(두 귀 = 두 위치)로 설계한다. 서포트는 SECS 2가 계산한 이상 FIR을 그대로 쓰고 IIR 근사는 하지 않는다. SECS 2 소스는 GPL이므로 클린룸을 지킨다: 워커에게 SECS 소스를 보여 주지 않고, 명세(`docs/rust/ROOM_CORRECTION.md` "Virtual room tuning v2")와 오라클 픽스처만 준다. 등가는 2.x 이식과 같은 방법으로 보장한다: `tests/migration/export_goldens_secs2.py`가 SECS 2를 오라클로 돌려 함수·단계 경계마다 `s2_*` 픽스처를 남기고(규약 `tests/migration/README-secs2.md`), Rust는 의존 순서대로 픽스처 하나씩 `MEASURE` 게이트로 맞춘다. 끝단 골든(`room_tuning_secs2_*.json`)은 그 위의 통합 검사다. 이식하는 워커는 내보내기 스크립트를 열거나 돌리지 않는다. PEQ 맞춤은 scipy(BSD-3)의 `least_squares` TRF를 옮긴 것이고 반복 상한에서 멈추는 경로까지 결과의 일부이므로, 이 포트를 다른 최적화기로 바꾸지 않는다. MIMO 정규 방정식은 블록 구조에서 바로 만들고 `faer`를 순차로 써서 스레드 수와 무관하게 같은 바이트를 낸다.
- **가상 베이스는 룸 보정과 같은 목표를 본다(ADR 0006).** 3.x 기본 `vbass_mode`는 `auto`(크로스오버를 측정의 저음 롤오프에서 찾음)이고 `legacy`가 2.x와 비트 단위로 같다. `manual`은 `vbass_freq`를 쓰며, `vbass_mode` 없이 `vbass_freq`를 주면 `from_kwargs`가 `manual`로 둔다. `auto`·`manual`은 레벨을 크로스오버 위 두 옥타브의 중앙값(룸 EQ v2 이득을 더한 응답)에 맞추고, 모든 스피커에 같은 지연 하나로 크로스오버 위상을 맞추며, 룸 보정이 켜져 있으면 룸 목표의 저역 모양을 따른다. 스피커마다 다른 지연은 같은 모노 저음을 내는 스피커끼리 상쇄시키므로 쓰지 않는다. 크로스오버가 룸 보정의 핸드오프 마스크에 필요하므로 서비스가 룸 보정 전에 측정을 열어 정한다. 2.x 오라클과 비교하는 테스트는 `oracle_defaults()`(legacy)를 쓴다.
- **가상 베이스의 저음 목표는 일반과 하만 가운데 고른다(ADR 0021).** 확장 필드 `vbass_target`의 기본 `standard`(화면의 '일반')는 위의 가상 베이스 그대로이고 출력이 바이트 단위로 같다. '플랫'이라 부르지 않는다(룸 보정이 목표를 주면 일반도 그 목표의 저역을 따른다). `harman`은 하만 인룸 스피커 목표에서 저음 없는 판을 뺀 선반 S(300 Hz 위는 0)를 가상 베이스 단계의 출력, 곧 측정 갈래와 합성 갈래를 더한 응답에 최소 위상 필터로 건다. 룸 보정이 켜져 있으면(범위·모드 무관) 룸 목표의 300 Hz 아래 모양 R = T(min(f,300)) − T(300)을 빼므로 필터는 S − R이고, 룸 목표가 이미 하만이면 결과가 거의 같다(작업 기록 `cli_vbass_harman_same`). 그래서 하만은 룸 EQ의 `legacy` 범위에서도 합성 저음에 그 목표의 모양을 먼저 입힌다. 일반은 그 범위에서 합성 저음을 평탄하게 두므로, 입히지 않으면 X가 합성 저음에 없는 R을 빼서 선반이 사라진다. 선반 값은 `impulcifer-dsp::harman`의 표이고 시험이 `data/`의 두 CSV와 대조한다. 실행 중에 CSV를 읽게 바꾸지 않는다(sdist와 안드로이드). `vbass_mode = legacy`와 함께 쓰면 요청을 거부한다. 다시 제안하지 말 것: 하만 곡선을 합성 저음에만 거는 것(낮은 크로스오버에서 선반이 줄거나 크로스오버에 계단이 생긴다), 룸 목표 위에 선반을 더하는 것(목표가 하만이면 저음이 두 번 올라간다).
- **룸 측정은 REW·Dirac Live 파일에서도 읽는다(ADR 0010).** `room_measurement_file`에 REW `.mdat`이나 Dirac Live `.liveproject`를 주면 그 파일의 임펄스 응답이 폴더의 `room-*.wav`를 대신하고, `room_measurement_map`(비우면 자동)이 측정을 슬롯과 귀 위치에 대응시킨다. 명세는 `docs/rust/EXTERNAL_MEASUREMENTS.md`, 읽는 코드는 `crates/impulcifer-io/src/external/`다. REW 파일은 Java 직렬화 스트림이고 저장된 샘플이 곧 유효한 응답이다(반전·시간 이동이 이미 반영돼 있으니 플래그를 다시 적용하지 말 것). Dirac 프로젝트는 측정 블록만 읽는다. 응답 행렬은 행이 위치, 열이 스피커인 행 우선 배열이고 μ = 255 μ-law다. 그 뒤의 필터 설계 블록을 풀어 읽지 않는다. 형식은 공개 명세와 파일로만 정한다. REW·Dirac 프로그램을 디컴파일하거나 후킹한 자료는 워커에게 보여 주지 않고 저장소에 넣지 않는다. 가져온 측정은 가상 룸 튜닝의 녹음 쌍을 만들지 않는다.
- **BRIR 측정과 헤드폰 측정도 같은 파일에서 읽는다(ADR 0011).** `brir_measurement_file`(+`_map`)은 폴더의 스피커 녹음을, `headphone_measurement_file`(+`_map`)은 `headphones.wav`를 대신한다. BRIR 대응은 `SLOT.left=ID`·`SLOT.right=ID`로 귀마다 하나이고, 쓰는 슬롯마다 두 귀와 FL이 있어야 한다. 헤드폰은 `left=ID,right=ID`다. Dirac은 입력이 하나라 가장 낮은 측정 위치가 왼쪽 귀, 그다음이 오른쪽 귀다. BRIR에서는 REW `startTime`으로 응답을 같은 시간축에 놓아 두 귀의 시간차를 지키고(룸 측정에는 이렇게 하지 않는다), 서비스가 스피커마다 시간차를 로그에 남기며 1 ms 초과와 옆쪽 전부 0을 경고한다. 시간차를 자동으로 고치지 않는다. 폴더 녹음과 파일 측정을 섞지 않으며(레벨 기준이 다르다), BRIR·헤드폰에는 프로젝트의 마이크 보정을 쓰지 않는다. IPC는 새 메서드 없이 `inspect_room_measurements`의 `purpose`로 용도를 받는다.
- **BRIR 측정은 녹음 파일 하나에서도 읽고, 잰 서브우퍼는 LFE가 된다(ADR 0016).** `brir_recording_file`에 모든 스피커의 sweep이 이어진 WAV를, `brir_recording_speakers`에 재생 순서(슬롯 코드, 건너뛸 자리는 `X`, 서브우퍼는 `LFE`·`LFE2`)를 준다. `brir_recording_sweep`이 없으면 폴더 녹음과 같은 방법으로 읽어 결과가 바이트 단위로 같고, 있으면(Dirac Live나 REW가 낸 로그 sweep) 그 sweep과의 상관으로 sweep의 자리를 찾아 녹음 전체를 한 번 나누어 응답을 얻는다. 찾은 sweep의 개수가 목록과 다르면 실패한다. 개수를 목록에 맞춰 고르면 약한 sweep(서브우퍼)이 말없이 빠지고 뒤의 스피커가 밀리므로 그렇게 고치지 않는다. sweep마다 구간을 잘라 나누는 것도 안 된다(잘린 다음 sweep이 번진다). `LFE`·`LFE2`는 슬롯 40개에 넣지 않고 `PipelineInputs.lfe`로 따로 넘긴다. 잰 LFE는 포맷 파일의 LFE 트랙에서 `lfe_mode`의 합성보다 앞서고, `hesuvi.wav`·`hrir.wav`·`responses.wav`에는 들어가지 않는다. 명세는 `docs/rust/SINGLE_RECORDING.md`이고, LFE의 처리는 아래 ADR 0017을 따른다.
- **룸 측정의 서브우퍼로 LFE를 만들고 보정한다(ADR 0017).** 슬롯마다 귓속에서 잰 서브우퍼가 있으면 그것, 없으면 룸 측정(`room_measurement_file`, 룸 보정을 켰을 때만 읽음)의 서브우퍼로 LFE 트랙을 만든다. 룸 측정의 레벨은 두 측정에 함께 든 스피커(셋 이상)의 100~250 Hz 레벨 차 중앙값으로 귓속 기준에 옮긴다. LFE 트랙은 시작점(두 귀 가운데 이른 쪽, 첫 피크에서 10%까지 거슬러 간 자리)을 정렬을 마친 FL 왼쪽 귀의 첫 피크에 두고, 120 Hz LR4 저역 통과(LFE 채널의 대역 한계)를 늘 건다. 룸 보정을 켜면 룸 서브우퍼로 서브우퍼 대역(롤오프 또는 20 Hz부터 대역 위 끝 또는 120 Hz까지) 안의 크기를 보정하며, 기준은 그 대역의 중앙값, 깎기 24 dB·올리기 6 dB이고 룸 보정 모드와 무관하다. 스피커 정렬, ITD, 스피커의 룸 보정, 가상 베이스, 감쇠, 채널 밸런스는 LFE에 걸지 않는다. 룸 측정의 시간축으로 서브우퍼를 늦게 놓는 것, 레벨 차를 스피커 하나에서 재는 것, 모드별 LFE 보정은 다시 제안하지 않는다. LFE 채널이 하나인 포맷 파일에서 `LFE`와 `LFE2`의 잰 트랙이 둘 다 있으면 처리를 마친 두 트랙을 귀마다 그대로 더해 쓰고, 그 사실을 작업 기록과 README의 LFE 원본에 적는다(ADR 0018, 3.20.0). LFE 채널이 둘인 22.2와 30.2는 따로 쓴다. 더한 트랙의 레벨을 낮추는 것과 두 서브우퍼 사이의 시간차를 되살리는 것은 다시 제안하지 않는다. 명세는 `docs/rust/LFE.md`다.
- **몰입형 포맷은 위치로 정한 슬롯에 대응한다(ADR 0007).** 3.x 스피커 코드는 40개(2.x의 15개 + 25개)이고 `crates/impulcifer-types/src/layouts.rs`의 `SLOTS`가 정본이다. NHK 22.2·Auro-3D 13.1·Dolby Atmos 24.1.10·DTS:X Pro 30.2의 채널은 같은 층에서 가장 가까운 슬롯에 대응하고, 다른 대응은 출처를 단 `MAPPING_EXCEPTIONS`에만 둔다(22.2의 FL은 60°라서 `WL`). 라벨이 아니라 위치로 맞추므로 포맷 라벨을 슬롯 코드로 쓰지 말고, FFmpeg의 `22.2` 순서(10~21번이 SMPTE와 다름)도 쓰지 않는다. 슬롯 순서는 hrir.wav·hesuvi.wav의 확장 트랙 순서이므로 바꾸지 않으며, 2.x와 비교하는 목록은 `*_2X` 상수로 남긴다. 포맷의 채널을 모두 측정하면 `<포맷>.wav`를 공식 순서로 쓰고(`layout_files`), 트랙은 언제나 이름으로 찾는다. `docs/brir-channel-order.md`의 3.x 표는 `crates/impulcifer-types/tests/channel_order_doc.rs`가 코드와 대조한다. Dolby Atmos 9.1·9.1.4·9.1.6(ADR 0009)은 9.1.6 교환 순서(Apple `kAudioChannelLayoutTag_Atmos_9_1_6`, AWS MediaConvert)와 그 순서에서 채널을 뺀 순서를 쓰고, 녹음 배치로 고르면 사이드가 5·6번, 리어가 7·8번 장치 채널이다(2.x의 7.1 계열 순서는 그대로 둔다). `auto`는 이 계열에서 빠짐없이 측정한 가장 큰 배치 하나만 쓰고(`ImmersiveLayout::within`), 측정이 다른 녹음 배치의 스피커와 꼭 같으면 빠진 채널을 알리지 않는다.
- **재지 않은 스피커와 LFE는 출력 파일에서만 채운다(ADR 0013).** `missing_speakers`(`silent`·`neighbor`)와 `lfe_mode`(`none`·`center`·`all`)의 기본값 `silent`·`none`은 출력이 바이트 단위로 그대로다. 채우기는 `fill_output`(`crates/impulcifer-dsp/src/stages/fill.rs`)이 출력 사본에만 하고 처리 단계·그림·`responses.wav`는 건드리지 않는다. 원본은 언제나 잰 스피커이고(채운 채널을 다시 원본으로 쓰지 않는다), 같은 쪽·같은 층에서만 고르며 높이 채널을 귀 높이 스피커로 채우지 않는다. `all`은 귀마다 잰 응답의 크기 제곱 평균에 120 Hz LR4 크기를 곱한 최소 위상 응답이고, 지연은 피크 위치의 중앙값 하나다. 지연이 다른 스피커 응답을 그대로 더하는 방식은 저역에서 상쇄되므로 다시 제안하지 않는다. `hesuvi.wav`·`hrir.wav`는 2.x 기본 부분만 채운다.
- **SOFA 파일은 직접 만든 HDF5 작성기로 저장한다(ADR 0019).** `sofa`를 켜면 `hrir.wav`와 같은 스피커와 샘플을 `brir.sofa`(`SimpleFreeFieldHRIR` 1.0, 슬롯의 공칭 방향, 2 m, LFE 제외)로 저장하고, `sofa_split_headphone_eq`를 켜면 헤드폰 보정을 뺀 `brir-no-headphone-eq.sofa`와 `headphone-eq.wav`도 저장한다. 명세는 `docs/rust/SOFA.md`다. libmysofa는 그룹의 링크를 조밀 저장소(fractal heap)에서만 읽고 링크 메시지(6번)가 있으면 파일을 거부하므로, `netcdf-writer`·`hdf5-writer`로 바꾸지 않는다. 원본 libmysofa는 64바이트가 넘는 압축 속성과 64 KiB 너머의 전역 힙도 거부하므로 전역 속성은 조밀 저장소에, 전역 힙은 데이터 앞에 둔다. Rust 이식판 `sofar`는 이런 파일도 열기 때문에, 작성기를 고치면 `mysofa2json -c`로 확인한다. `RoomType`은 규약이 강제하는 "free field"로 두고 방에서 잰 응답이라는 사실은 `Comment`에 둔다. 출력은 결정적이어야 하고 날짜는 `SOURCE_DATE_EPOCH`를 따른다. 앱 버전은 SOFA 속성에 넣지 않는다(버전만 올려도 바이트가 바뀌어 brir-3x가 실패한다). `APIVersion`은 작성기 형식 버전 `SOFA_WRITER_VERSION`이고, 작성기가 저장하는 바이트가 바뀔 때만 올린다. `brir-3x.yml`이 `.sofa`도 해시하고, 데모 출력을 원본 libmysofa(`mysofa2json -c`)와 pyfar `sofar`의 규약 검사로 연다.
- **양 귀 도착 시차(ITD)는 늘 재서 보고하고, 보정은 고른다(ADR 0014).** BRIR 작업은 `crop_heads` 직후(`align_ipsilateral_all` 앞)에 스피커마다 ITD, 거울 쌍의 비대칭, 머리 회전 추정, 센터 자리의 공통 오프셋, 30~120 Hz 좌우 차(입력 체인 불균형), 4~12 kHz 비대칭을 재어 작업 결과의 `alignment`, 작업 기록, README에 남긴다. 헤드폰 보정을 켜면 헤드폰 녹음의 좌우 차와 합쳐 최종 BRIR의 예상 좌우 차를 내고 2 dB 이상이면 경고한다(헤드폰 보정은 왼쪽 귀를 0 dB로 맞춘 뒤 같은 양만큼 오른쪽도 옮기므로, 두 세션에서 마이크가 다른 입력에 꽂혀 있으면 감도 차가 두 배가 된다). `itd_mode`(`off`·`symmetric`·`model`)와 `head_radius`는 확장 설정이고 기본 `off`의 출력은 바이트 단위로 그대로다. `symmetric`은 공통 오프셋을 뺀 뒤 거울 쌍의 |ITD|를 평균으로 맞추고, `model`은 구형 머리 모델(Woodworth)을 목표로 한다. 보정은 한 귀 전체를 FFT 선형 위상으로 늦추는 소수 샘플 지연이며 앞당기지 않는다(1.5 ms 초과는 건너뛰고 알림). ITD 추정은 `impulcifer-dsp::itd` 하나이고 녹음 점검도 그것을 쓴다(녹음 점검은 최대 지연 1 ms, 처리 단계는 1.5 ms). 녹음 점검은 측정마다 `lf_ild_db`를 재어 입력 감도 차(3 dB 이상)와 헤드폰 녹음의 짝 불일치(예상 2 dB 이상)를 경고한다. 명세는 `docs/rust/ALIGNMENT.md`다. 다시 제안하지 말 것: ITD 보정을 정수 이동으로 대신하는 것, 두 귀를 반씩 당기고 미는 것, 레벨 불균형의 자동 보정, 앞 쌍과 뒤 쌍의 ITD 합을 평균해 머리 회전을 재는 것(회전이 지워진다).
- **SECS 2R의 엔진 개선은 클린룸으로 들여온다(ADR 0015).** 유지보수자가 SECS 2R(GPL-3.0/AGPL-3.0)에 넣은 방 보정·MIMO 개선 열두 가지를 가상 룸 튜닝 2에 다섯 묶음으로 옮긴다. 2R 코드를 읽고 쓰는 구현, 2R 크레이트 의존, 2R 공개 API 호출은 모두 안 된다. 2R은 오라클로만 쓴다. 2R 체크아웃 안의 기능 플래그 예제(이 저장소에는 없다)가 낸 `tests/migration/goldens/s2r_*` 픽스처(규약 `tests/migration/README-secs2r.md`, 인코딩은 `s2_*`와 같고 glibc에서 낸다)와 명세(`docs/rust/ROOM_CORRECTION.md`의 3.13.0 표시 부분)만 워커에게 주고, 작업서에 2R 저장소의 경로를 적지 않는다. 묶음 1(3.13.0)은 `room_tuning2_dip_limit`(딥 제한), `room_tuning2_low_protect`(저역 보호: 롤오프 탐색, 설계 곡선 마스크, PEQ 중심 클램프, 실현 응답 제한, FIR DC 보정), `room_tuning2_bands`(추가 보정 구간 최대 넷, 겹치면 병합)와 늘 켜진 PEQ 잔차 보호다. 기본값의 출력은 바이트 단위로 그대로이고, brir-3x 시나리오 셋이 켠 상태를 돈다. 묶음 2(3.14.0)는 `room_tuning2_lf_align`(200 Hz 아래 총 군지연을 3~6 kHz 도착에 맞추고 당기는 양을 1.5주기로 묶음, FIR 모드만), `room_tuning2_mode_decay`(두 귀의 후보를 합쳐 오래 울리는 모드에 극을 바꾸는 컷 최대 넷), `room_tuning2_hf_phase`(보정 구간 위 고정 위상 회전을 지연을 늘리는 쪽으로만 되감음, FIR 모드만)이고, 저역 보호를 켠 linear·x ms에서 위상 해상도 후보를 마지막 Limit 전에 비교하도록 고쳤다. 데모의 실현 호출과 도착 결합 중간값은 첫 PEQ 맞춤에 따라 달라지므로 보고 전용이고, 오라클 입력을 그대로 쓰는 전 해상도 사례와 합성 사례가 게이트다. 묶음 3(3.15.0)은 `room_tuning2_high_basis`(`strict`·`lenient`: 100~500 Hz 1/3옥타브 감쇠를 두 귀와 모든 스피커에서 모아 슈뢰더 추정이 중심에 닿는 가장 높은 대역의 중심, 엄격한 값 아래로는 내려가지 않음)와 `room_tuning2_high_transition`(1·2·4, `clamp(v*m, 100, 500*m)`, 방 부피와 `schroeder_freq`가 없으면 500 Hz 그대로), `room_tuning2_input_hp`(10~50 Hz 아날로그 8차 버터워스: RC는 보지 않고 MIMO 설계는 모든 긴 스펙트럼에 곱해 보며, 출력에는 진단을 잰 뒤 마지막에 측정 여부와 관계없이 모든 스피커에 건다), 늘 켜진 짝 위상 보고(정렬된 귀속 BRIR의 긴 스펙트럼 × 보정 필터 × 레벨, 40~200 Hz 여섯 대역, 귀마다, −6 dB 이하 짝 여섯까지)다. 상한 대역 SOS는 3.5.0부터 쓰던 Impulcifer의 버터워스 포트를 그대로 써서 오라클과 1~2 ulp 다르므로 Curve로 판정하고, 감쇠 교차 인덱스는 정확히 같다. brir-3x의 너그러운 기준 시나리오는 `--room_volume=95`를 쓴다(데모에서 너그러운 값이 엄격한 값보다 높아지는 부피). 위치가 셋 이상 필요한 '위치 일치도' 근거, 설정으로 스피커 극성을 뒤집는 것, 서브·XO에 딸린 항목, MIMO IIR 근사는 들여오지 않는다. 묶음 4(3.16.0)는 `room_tuning2_mimo_early`(MIMO 최소제곱의 늦은 구간이 시작하는 자리, 5~60 ms, 기본 60. 대역 가드의 60 ms와 꼬리 가드의 300 ms는 따르지 않는다)와 `room_tuning2_mimo_ear_guard`(대역·꼬리 가드를 귀마다 판정하고, 꼬리 모드는 두 귀의 합으로 고른다. 마지막으로 거부한 크기의 귀를 작업 기록과 README에 남긴다)다. 2R은 위치가 셋 미만이면 MIMO를 돌리지 않지만 그 검사가 바깥 함수에만 있어, 픽스처는 `s2_mimo_*`의 두 귀 입력을 2R의 안쪽 설계·가드 함수에 넣어 냈다(`S2R_GOLDENS`). 합성 가드 사례는 모든 대역이 같은 dB만큼 바뀌어 기록 대역이 반올림으로 정해지므로 동점 후보 안에 있는지만 보고, 실제 입력의 설계 70개에서는 대역·모드·귀를 정확히 비교한다. 묶음 5(3.17.0)는 녹음 점검의 스피커 상대 극성이다(`docs/rust/ALIGNMENT.md`의 'Speaker polarity'). 직접음 6 ms 구간의 300~3000 Hz 가중 상관을 같은 쪽 귀로만 비교하고(가운데는 두 귀의 평균, 왼쪽과 오른쪽은 비교하지 않음), |r| ≥ 0.5인 짝으로 다수와 반대인 스피커(`record_check_speaker_polarity`)와 다수가 없는 갈림(`record_check_speaker_polarity_split`)을 경고한다. 마이크 하나가 뒤집혔거나 왜곡이 큰 녹음은 비교에서 빠지고, 앞선 녹음의 직접음 구간은 녹음 결과의 `direct`를 화면이 앱 세션 동안 들고 있다가 `reference_measurements`로 돌려준다. 출력 파일은 바뀌지 않는다. 이것으로 ADR 0015의 다섯 묶음을 모두 들여왔다.
- **cpal 백엔드(macOS·Linux)는 장치 자신의 채널 수로 스트림을 만든다.** cpal의 CoreAudio 호스트는 장치의 현재 총 채널 수 하나만 알려 주므로, 요청한 채널 수와 정확히 같아야 스트림을 만들게 하면 16채널 인터페이스에서 7.1.4(12채널)도, 8채널 HDMI에서 스테레오도 재생하지 못한다. 재생은 남는 장치 채널을 무음으로 채우고, 녹음은 앞쪽 채널만 쓴다(`cpal_backend.rs`). 정확한 일치 조건으로 되돌리지 말 것.
- **macOS의 HDMI 출력은 리시버의 채널 순서로 받는다(ADR 0012).** 녹음 요청의 `channel_order`(`auto`·`standard`·`hdmi`)가 sweep 트랙을 장치 채널에 놓는 순서를 정한다. `auto`는 macOS에서 CoreAudio가 연결 방식을 HDMI·DisplayPort로 알리는 출력에서만 `hdmi`이고, 다른 플랫폼에서는 언제나 `standard`다. 연결 방식은 `impulcifer-audio-io::transport`가 coreaudio-rs의 안전한 함수로 읽는다. coreaudio-rs는 cpal이 쓰는 것과 같은 버전이다. CoreAudio 채널 레이아웃은 unsafe 호출이 필요해 읽지 않는다. `system_profiler` 같은 외부 명령으로 바꾸지 말 것. 하위 프로세스 게이트를 피하려고 별칭을 쓰는 것도 안 된다. `hdmi`는 앞의 여덟 채널을 CEA-861 슬롯(3번 LFE, 4번 FC, 5·6번 사이드, 7·8번 백)에 맞추며 5.1·7.1·7.1.x·9.1 계열에만 있다(`hdmi_track_order`). 화면은 `window.confirm`·`alert`·`prompt`를 쓰지 않고 자체 대화상자(`askDialog`)로 묻는다. WKWebView는 `confirm`에 바로 false를 돌려주므로 맥에서 녹음 버튼이 반응하지 않았다(`screen_never_calls_the_browser_dialogs`). 앱 번들의 `Info.plist`(마이크 권한 문구)와 `Entitlements.plist`(audio-input)를 지우지 말 것. 둘 중 하나라도 없으면 macOS가 앱에 무음만 준다. 서명 순서는 Developer ID 비밀값(있으면 서명과 공증), 프로젝트의 자체 서명 인증서(`apps/impulcifer-app/macos-signing/`), 임시 서명(`signingIdentity: "-"`)이다. 자체 서명 인증서는 모든 릴리스의 지정 요구사항을 같게 만들어 마이크 권한이 업데이트 뒤에도 남게 한다(ADR 0012 7항). `identity.p12`의 암호는 업데이터 서명 비밀값에서 유도하므로, 그 비밀값을 바꾸면 `.github/scripts/macos_signing_identity.sh generate`로 인증서를 다시 만들어야 한다. 이 스크립트를 쓰지 않고 `APPLE_CERTIFICATE`로 넘기지 말 것. Tauri는 그 경로에서 Apple 이름 접두어가 붙은 인증서만 찾는다.
- **녹음은 취소할 수 있고, 출력 채널이 모자라도 막지 않는다.** 녹음 작업은 취소할 수 있으며, 취소하면 아무 파일도 남기지 않는다(기존 파일에 덧붙이는 녹음도 그대로 둔다). 출력 장치의 채널 수가 재생할 트랙보다 적으면, 유지보수자의 결정에 따라 녹음을 막지 않고 장치가 가진 채널만 낸다. 화면은 sweep이 나가지 않을 스피커를 장치 채널 표와 녹음 버튼, 확인 창에서 알리고, 서비스는 `recording_output_channels_short`로 로그와 결과(`output_channels`)에 남긴다.
- **Windows 오디오는 WASAPI만.** ASIO·DirectSound·MME 없음. 기본(`share_mode=auto`)은 exclusive 우선, shared+auto-convert 폴백. 사용자가 exclusive나 shared를 고정하면 폴백 없이 열고, 거부되면 `share_mode_refused`로 실패를 그대로 알린다. cpal 백엔드(macOS/Linux)는 고정 선택을 받지 않는다. exclusive는 float32만 요청하지 않는다(issue #328). float32 → int32 → 32비트 그릇의 int24 → 3바이트 int24 → int16 순서로, 형식마다 채널 마스크 후보와 함께 시도하고, `IsFormatSupported`를 통과해도 `Initialize`가 형식을 거부하면 다음 후보로 넘어간다(질의는 S_OK인데 Initialize가 0x88890008인 장치가 있다). float32 전용으로 되돌리지 말 것. Windows 기본 설정('단독 모드 응용 프로그램에 우선 순위 제공')에서는 다른 앱이 같은 장치를 shared로 쓰고 있어도 exclusive가 열리고 그 앱의 스트림이 끊긴다. 그 설정을 끈 채 다른 앱이 쓰고 있을 때(`AUDCLNT_E_DEVICE_IN_USE`)와 단독 모드를 금지했을 때(`AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED`)만 `AudioError::ExclusiveUnavailable`이고, `auto`는 이것도 shared로 다시 시도하지만 `CachedBackend`는 기억하지 않는다(일시적인 상태라서). exclusive 재생은 Start 전에 버퍼 하나를 무음으로 채우고, 데이터를 다 넣은 뒤에는 무음을 채우며 패딩이 그 무음 이하가 될 때 멈춘다. VB-Cable은 exclusive에서 Start 전 버퍼를 버리고 마지막 주기를 다음 데이터가 올 때까지 붙잡기 때문이다(`docs/rust/HARDWARE.md` 2026-11-30). CI에는 오디오 장치가 없어 이 두 규칙이 빠져도 잡지 못하니 지우지 말 것. 프로브는 장치를 잡지 않도록 질의만 한다.
- **작업 분배.** unsafe 단인 `impulcifer-sys-win`은 Daybreak 워커, 나머지 크레이트(`impulcifer-audio-io` 포함)는 ASTRA 워커가 작업서 단위로 구현한다. 작업서는 `docs/rust/packets/`에 둔다.
- **CI.** `.github/workflows/rust.yml`이 fmt·clippy·게이트·3 OS 테스트를 돈다. 릴리스는 `release-3x.yml`이 master push마다 자동으로 낸다(아래 "빌드 / 릴리스 파이프라인"). Rust 경로는 2.x 게이트의 `EXCLUDE`에 있어 2.x 발행을 건드리지 않는다.
- **3.x BRIR 무결성(SHA-256).** `brir-3x.yml`이 PR의 기준 커밋과 PR에서 릴리스 CLI를 같은 러너에 빌드해 `data/demo`를 50개 시나리오(룸 EQ v2 범위 넷, 가상 룸 튜닝 넷, 가상 룸 튜닝 2 열여섯, 가상 베이스 일곱, 몰입형 포맷 파일, 재지 않은 스피커와 LFE 채우기 둘, REW 측정 파일을 룸·BRIR·헤드폰 측정으로 쓰는 셋, ITD 보정 둘, 녹음 파일 하나를 BRIR 측정으로 쓰는 둘, 룸 측정의 서브우퍼로 LFE를 만들고 보정하는 둘, 서브우퍼 둘을 LFE 하나로 합치는 하나, SOFA 내보내기 하나 등)로 돌리고, 나온 WAV와 SOFA 파일 전부의 SHA-256이 같아야 통과시킨다. PR 쪽은 `RAYON_NUM_THREADS=1`로 한 번 더 돌려 스레드 수와도 무관해야 한다. 바이트는 플랫폼 수학 라이브러리에 따라 달라지므로 저장해 둔 해시는 없다. 출력을 일부러 바꾸는 PR은 `brir-change` 라벨을 달고(기준 비교만 경고로 바뀌고 스레드 검사는 그대로) 차이의 근거를 PR 설명에 남긴다. 시나리오마다 그것을 돌릴 수 있는 첫 3.x 버전을 적는다. 기준 CLI가 그보다 오래됐을 때만 기준 실행 실패가 '기준 없음' 경고이고, 그 밖의 기준 실행 실패는 라벨과 무관하게 검사 실패다. 시나리오를 더하거나 기존 시나리오에 새 옵션을 넣으면 그 옵션을 내는 버전을 적는다. 시나리오 목록과 로컬 실행법은 `.github/scripts/brir_3x_integrity.py`에 있다. DSP를 병렬화할 때는 map만 쓰고, 부동소수점 누적은 원래 순서대로 순차 실행한다.
- **로컬 검증.** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- --no-deps -D warnings`, `cargo test --workspace`. 안드로이드 작업은 이것 대신 아래 '안드로이드 작업의 검증'을 따른다.
- **성능 감사.** 크레이트가 착륙하면 ASTRA에게 `docs/rust/packets/PA-astra-perf-audit.md` 기반의 `PAnn-astra-perf-<crate>.md`를 맡겨 같은 머신에서 2.x와 비교 측정한다(`benches/perf.rs` 대 `tests/migration/bench_oracle_<crate>.py`). 상대는 최신 CPython(`py -3.14`, 필요하면 free-threaded 3.14t)에서 도는 2.x다. M2·M5의 전체 감사에서는 최대 상주 메모리도 같이 잰다. 모든 연산에서 파이썬 이상이어야 하고 골든은 그대로 통과해야 하며, 보고서는 `docs/rust/perf/<crate>.md`, 등록부 항목은 `perf.<crate>`다. 파이프라인 전체(M2)와 출시 전(M5)에 한 번씩 더 돈다. 기능의 `implemented` 등록은 패리티(골든) 게이트이고 성능 감사는 별도의 `perf.<crate>` 항목으로 추적한다. 크레이트는 그 항목이 `implemented`가 되기 전까지 '감사 전' 상태이며, M2(`perf.pipeline-demo`)와 M5(`perf.release`)의 종료 조건에 들어간다. 파이썬보다 느리면 완료가 아니다.

## 네이티브 화면 (3.x, ADR 0024)

데스크톱 앱에는 화면이 둘 있다. 기본값은 타우리(웹뷰) 화면이고, 설정에서 고르거나 `--frontend=native`를 주면 GPUI로 만든 네이티브 화면(`apps/impulcifer-native`)이 열린다. 결정의 정본은 `docs/adr/0024-native-screen-on-gpui.md`다. 안드로이드에는 넣지 않는다.

- **기본값은 타우리다.** 네이티브의 안정성을 유지보수자가 따로 증명하기 전에는 바꾸지 않는다. 2.x가 남긴 설정값 `ctk`도 타우리로 처리한다.
- **배치와 모양은 2.x의 CustomTkinter 화면을 따른다.** Stable은 `gui/tabs/`의 큰 패널과 위쪽 탭, 체크박스, 전체 폭 실행 버튼이고, Studio는 `gui/skins/`의 사이드바와 번호 붙은 카드, 스위치가 왼쪽에 있는 옵션 상자다. 화면을 고칠 때는 `gui_main.py`로 CTk 화면을 직접 띄워 나란히 비교한다. 배치만 옮긴 3.27.0은 유지보수자가 돌려보냈다. 웹뷰 화면의 모양은 본뜨지 않는다. 웹뷰에서 가져온 것은 색의 세기와 고급 옵션의 탭뿐이다.
- **색은 Pulse다.** 색, 간격, 글자 크기는 `theme.rs`에만 두고, 색은 CTk의 `gui/theme/pulse.json`, 웹뷰의 `styles.css`와 같은 값이다. 강조색은 고른 항목, 켜진 항목, 실행 버튼, 진행 상태에 쓰고 녹음 시작은 빨간색이다. 드롭다운과 찾아보기 버튼을 강조색으로 채우지 말 것. 글자와 배경의 대비 4.5:1은 시험이 확인한다.
- **설명 문장을 화면에 늘어놓지 않는다.** 이름 옆 표시의 툴팁에 넣는다. 화면에 남기는 것은 고른 파일을 확인한 결과, 경고와 오류, 저장 위치, 머리 돌려 측정의 안내다.
- **작업의 진행 상태는 모달에만 표시한다**(`sheet.rs`). 시작 버튼을 누르면 뜨고, 도는 동안에는 닫히지 않는다. 창 바닥의 표시줄을 되살리지 말 것.
- **서비스는 `desk.rs`만 부른다.** `Desk`는 `Operations`를 언제나 백그라운드에서 부른다. 화면 코드에서 파일을 읽거나 기다리는 함수를 부르면 크레이트의 `clippy.toml`이 막고, `Operations`라는 이름을 다른 파일이 쓰면 정책 시험(`only_the_desk_of_the_native_screen_names_operations`)이 실패한다. JSON 커맨드를 거치게 바꾸지 않는다. 답은 `Latest`로 받아 먼저 한 질문의 늦은 답이 화면에 닿지 않게 한다.
- **처리 옵션은 `options.rs`의 표에 있다.** 표의 한 줄이 이름, 입력 방법, 보일 조건, 요청에 들어갈 곳을 정한다. 화면에 없는 옵션은 요청에도 넣지 않는다. 고급 옵션의 네 탭과 '세부 설정 직접 지정'은 묶음(`Fold`)마다 스위치가 있고 꺼진 채로 시작한다. 묶음이 꺼져 있으면 `Entered::text`가 그 옵션의 시작값을 반환하므로, 입력한 값이 요청이나 다른 옵션의 조건에 쓰이지 않는다. 비워 두면 기본값이라는 이유로 스위치를 없애지 말 것. `ProcessingConfig`나 `RecordingOptions`에 필드를 추가하면 이 화면에도 추가한다. 빠뜨리면 이 크레이트의 시험이 실패한다.
- **문자열은 웹뷰 화면과 같은 카탈로그를 쓴다**(`crates/impulcifer-service/locales/`, 아홉 파일).
- **시작 표식.** `apps/impulcifer-app/src/startup.rs`가 네이티브를 시작하기 직전에 설정 옆에 `native-starting`을 만들고, 첫 프레임이 나온 뒤 `on_shown`이 지운다. 남아 있으면 다음 실행은 타우리로 시작하고 이유를 알린다. `on_shown`을 창을 만든 때로 앞당기지 말 것. 첫 프레임을 표시하다 죽는 실패를 놓친다.
- **GPUI는 `vendor/`의 수정본이다.** `.cargo/config.toml`의 `[patch.crates-io]`가 연결한다. `Cargo.toml`로 옮기지 말 것. 파이썬 소스 배포본에는 `vendor/`가 없어 pip 빌드가 실패한다. 수정본은 여기서 직접 고치지 않고 Coy에서 고친 뒤 다시 복사하며, GPUI의 버전도 Coy와 함께 올린다(`vendor/README.md`).
- **검증.** `cargo test -p impulcifer-native -p impulcifer-policy`와 Clippy를 돌리고, `python tests/app_smoke/native_start.py --exe target/debug/impulcifer-app`으로 첫 프레임까지 확인한다(`rust.yml`이 세 OS에서 같은 검사를 하고 화면 그림을 `native-start-<OS>`로 남긴다). 화면을 고쳤으면 `cargo run -p impulcifer-native --example stand_in`으로 직접 열어 본다. 가짜 오디오 장치를 쓰므로 소리를 내지 않는다. 두 스킨과 두 테마를 보고, 가장 작은 창(800x560)에서 독일어와 러시아어가 잘리지 않는지 본다.

## 안드로이드 앱 (3.x, ADR 0020)

안드로이드 앱은 데스크톱과 같은 Tauri 셸에 휴대폰용 화면을 얹은 것이다(3.22.0). 결정의 정본은 `docs/adr/0020-android-app.md`, 빌드와 서명은 `docs/rust/PACKAGING.md`의 "Android", 화면은 `docs/rust/UI.md`의 "안드로이드 화면"이다. 범위는 유지보수자가 2026-11-15에 정했다. 3.x를 바탕으로 하고, 안드로이드에서 할 일이 없는 녹음만 빼며, 화면은 Studio를 토대로 작은 화면과 터치에 맞게 새로 만들고 Stable은 옮기지 않는다. 2.x Python 트리는 이식하지 않는다.

- **셸은 라이브러리다.** `apps/impulcifer-app/src/lib.rs`의 `run()`이 셸이고 `main.rs`는 그것을 부르는 데스크톱 실행 파일이다(`windows_subsystem` 속성은 `main.rs`에 남는다). 안드로이드는 같은 크레이트의 cdylib을 읽어 `tauri::mobile_entry_point`로 같은 함수에 들어간다. 데스크톱 전용 의존성(대화상자, 업데이터, dark-light, Velopack, 녹음 백엔드)은 `cfg(not(target_os = "android"))` 아래에 있고, `capabilities`는 공용(`default.json`)과 데스크톱용(`desktop.json`)으로 나뉜다. 안드로이드 빌드에 없는 플러그인의 권한을 `default.json`에 넣으면 안드로이드 빌드가 실패한다. Windows 매니페스트(공용 컨트롤 6판, 고해상도)는 GPUI가 넣는 것 하나뿐이고(`vendor/gpui/resources/windows/gpui.manifest.xml`) GPUI를 링크하는 모든 실행 파일에 들어간다. `tauri_build::build()`로 되돌리면 매니페스트가 둘이 되어 링크되지 않고, 매니페스트를 빼면 라이브러리의 단위 시험 실행 파일이 Windows에서 `STATUS_ENTRYPOINT_NOT_FOUND`로 시작하지 못한다.
- **녹음 백엔드는 안드로이드 의존성에 없다.** cpal·`impulcifer-sys-win`·coreaudio-rs가 들어오면 `android.yml`의 `check` 잡이 `cargo tree`로 잡는다. `bootstrap`의 `capabilities.recording`은 백엔드의 `can_record()`다.
- **파일은 실제 경로로 다룬다.** 앱은 '모든 파일 접근'(`MANAGE_EXTERNAL_STORAGE`)을 받고, 서비스는 데스크톱과 같이 측정 폴더를 경로로 읽고 결과를 그 폴더에 쓴다. 폴더와 파일은 화면의 탐색기가 `list_directory`로 고른다. 시스템 선택기의 `content://` 주소를 경로로 바꿔 쓰는 방식은 다시 제안하지 않는다. 가장 낮은 판은 안드로이드 11(API 30)이다.
- **플랫폼만 아는 것은 Kotlin 플러그인이 답한다.** `gen/android/app/src/main/java/dev/impulcifer/app/ImpulciferPlugin.kt`가 권한 상태와 설정 화면, 저장소 볼륨, 기기와 안드로이드 판, 시스템 테마, 창과 시스템 막대의 색, 폴더 열기를 맡는다. Rust는 `src/android.rs`에서 `run_mobile_plugin`으로만 부르고, 서비스는 `HostAdapter`의 `platform_info`·`storage_access`·`request_storage_access`·`storage_roots`로 받는다. 화면이 이 명령을 직접 부르게 하지 않는다. JNI를 손으로 쓰지 않는다(unsafe 허용치는 그대로 0이다).
- **`gen/android`는 커밋된 Gradle 프로젝트다.** `tauri android init`(CLI 2.11.4)이 만든 것을 고쳤으므로 다시 생성하면 `MainActivity.kt`, 플러그인, 매니페스트, 벡터 아이콘, `buildSrc`의 변경, 계측 시험이 사라진다. Gradle만 따로 돌리면 Rust 라이브러리를 빌드하지 못한다(Tauri CLI의 스크립트가 `tauri android build`를 부모 프로세스로 요구한다). Kotlin 쪽만 필요한 작업은 `-PskipRustBuild=true`를 준다.
- **`MainActivity`가 하는 세 가지를 지우지 말 것.** Rust가 시작하기 전에 `TMPDIR`을 앱의 캐시 폴더로 둔다(없으면 서비스의 임시 파일이 앱이 쓸 수 없는 `/data/local/tmp`로 간다). 웹 화면을 시스템 막대와 키보드 사이에 놓는다(화면은 안전 영역 여백을 직접 다루지 않는다). 액티비티가 닫힐 때 프로세스를 끝낸다. Tauri는 그때 `exit()`를 부르는데 WebView 스레드와 겹쳐 프로세스가 비정상 종료한다(android.yml 실행 43670857652).
- **프로세스는 액티비티와 함께 끝난다.** 그래서 작업이 도는 동안 화면은 뒤로 가기로 앱을 떠나지 않는다(`chrome.js`의 `handleBack`, 갤러리가 검사한다). 이 규칙을 풀면 뒤로 가기 한 번에 처리 중인 작업이 사라진다.
- **번들 데이터는 라이브러리 안에 있다.** APK 안의 파일은 경로로 열 수 없으므로, 처리에 쓰는 기본 테스트 신호를 `include_bytes!`로 넣고 시작할 때 앱 데이터 폴더에 쓴다(`src/android.rs`의 `BUNDLED_DATA`, `src/bundled.rs`). `tauri.android.conf.json`이 데스크톱의 `bundle.resources`를 뺀다. 서비스가 경로로 읽는 번들 파일이 늘면 `BUNDLED_DATA`에도 넣는다.
- **업데이트는 링크를 여는 데까지다.** 설치 종류 `apk`는 릴리스의 `-<arch>.apk` 자산을 골라 브라우저로 연다. 자산 이름 `Impulcifer-<버전>-aarch64.apk`를 바꾸면 `update/check.rs`도 함께 바꾼다. 앱이 APK를 받아 설치하게 하지 않는다.
- **APK 서명 키는 하나이고 다시 만들지 않는다.** `apps/impulcifer-app/android-signing/`의 `release.p12`는 업데이터 서명 비밀값에서 유도한 암호로 잠긴 키 저장소이고 `certificate.pem`은 그 공개 인증서다(macOS 인증서와 같은 방식, ADR 0012). 안드로이드는 같은 키로 서명한 APK만 설치된 앱 위에 깔기 때문에, 키를 새로 만들면 설치본이 업데이트를 받지 못한다. `.github/scripts/android_signing_key.sh generate`는 파일이 있으면 거부한다. 업데이터 비밀값을 바꿔야 하면 먼저 옛 비밀값으로 저장소를 풀어 새 암호로 다시 잠근다. 이 스크립트의 `generate`와 `sign`의 출력은 `$(...)`로 받지 않는다(암호를 가리는 명령이 러너에 닿지 않아 로그에 남는다). 릴리스 잡은 서명 인증서가 저장소의 것과 다르면 실패한다.
- **FFmpeg가 필요한 입력(TrueHD·MLP)은 앱에서 지원하지 않는다.** 안드로이드 앱은 내려받은 실행 파일을 돌릴 수 없다. 탐색은 PATH만 본다(Termux에서 도는 CLI용).
- **선택 상자의 목록은 앱의 시트다(3.22.1).** 안드로이드 WebView는 `<select>`를 누르면 시스템의 회색 목록 대화상자를 띄운다. `ui/optionsheet.js`가 문서에서 `mousedown`의 기본 동작을 막고 `click`에서 `#option-sheet`를 연다. 선택 상자는 그대로 값과 이벤트의 주인이므로 기능 스크립트는 고치지 않는다. 선택 상자를 버튼이나 다른 요소로 바꾸지 말 것. 갤러리와 요청 비교가 선택 상자의 값을 읽고 쓴다. 새 선택 상자는 라벨(`label for`, 감싸는 `label`, `aria-label` 중 하나)만 있으면 되고, 갤러리가 페이지의 모든 선택 상자에 제목이 있는지 본다. 갤러리는 누르는 동안의 `:open`으로 WebView 자체 목록이 열리지 않았는지 검사하고, 에뮬레이터 시험이 실제 터치로 같은 것을 본다.
- **화면은 한 벌의 동작 코드를 두 페이지가 쓴다.** `ui/android.html`은 Studio의 id를 그대로 쓰는 새 마크업이고 기능 스크립트는 데스크톱과 같은 파일이다. 기능은 `app.js`의 `FEATURES`에서 `root` 요소가 페이지에 있을 때만 돈다. 처리 옵션을 더할 때는 기능 스크립트 한 곳과 두 페이지의 마크업을 고친다. 안드로이드 페이지에 같은 id의 요소가 없으면 갤러리의 요청 비교가 실패한다.

### 안드로이드 작업의 검증

안드로이드 작업(안드로이드 대상 코드와 빌드 설정, 안드로이드 화면, 안드로이드를 위해 3.x 크레이트를 고친 변경)에는 아래 'PR 전 검증 절차'(2.x의 Tier 1~3)를 적용하지 않는다. 2.x 트리를 고치지 않으므로 Python 문법 검사, ruff, pytest, 2.x BRIR 해시 비교로 확인할 것이 없다. 2.x를 함께 고친 PR만 그 부분에 Tier 1~3을 돌린다. 안드로이드 작업에서 돌리는 것은 여섯 가지다.

1. `cargo fmt --all -- --check`
2. 고친 크레이트의 Clippy를 호스트 대상과 안드로이드 대상에서 한 번씩 돌린다. 안드로이드 쪽은 `cargo clippy -p <크레이트> --no-default-features --target aarch64-linux-android --all-targets -- --no-deps -D warnings`다. 셸(`impulcifer-app`)은 `--lib`로 돌리고, Tauri CLI가 빌드 때 넣는 변수를 손으로 준다: `WRY_ANDROID_PACKAGE=dev.impulcifer.app`, `WRY_ANDROID_LIBRARY=impulcifer_app_lib`, `WRY_ANDROID_KOTLIN_FILES_OUT_DIR=<빈 폴더>`, `TAURI_ANDROID_PACKAGE_NAME_APP_NAME=app`, `TAURI_ANDROID_PACKAGE_NAME_PREFIX=dev_impulcifer`(`android.yml`의 `check` 잡과 같다).
3. `cargo test -p impulcifer-policy`(unsafe 금지, unsafe 허용치, 기능 등록부)
4. 고친 크레이트의 테스트. 안드로이드 기기의 Termux 위에 올린 리눅스 컨테이너(proot-distro)에서는 `cargo test -p <크레이트> --no-default-features --target aarch64-linux-android`가 안드로이드용 시험 실행 파일을 그 자리에서 돌린다. 빌드한 실행 파일은 Termux에서 직접 돌려도 된다. 이때 `TMPDIR`을 쓸 수 있는 폴더로 준다. 없으면 임시 파일이 `/data/local/tmp`로 가서 `impulcifer-service`의 `sweep_grid` 시험 여섯이 실패한다. 3.22.0에서는 `impulcifer-service`의 lib·`ipc`·`updater` 시험과 `impulcifer-app`의 lib 시험을 이 구성으로 확인했다. 이 컨테이너의 호스트 대상에서는 `os_description_names_the_platform`이 실패한다. 휴대폰 커널이 `/proc/sys/kernel/osrelease` 읽기를 막기 때문이며 CI의 리눅스에서는 통과한다.
5. 화면 스크립트를 고쳤으면 `apps/impulcifer-app`에서 `npm run typecheck`와 `npm run test:contracts`. Termux에서는 `npm run typecheck`가 `tsc`를 찾지 못하므로 `node node_modules/typescript/bin/tsc -p tsconfig.json`으로 돌린다. 화면이나 카탈로그를 고쳤으면 갤러리(`apps/impulcifer-app/tests/ui_gallery.py`)와 `cargo test -p impulcifer-service --test ui_catalog`도 돌린다. 갤러리는 안드로이드 페이지를 휴대폰 크기로 그리고, 데스크톱 Studio와 같은 요청을 보내는지, 뒤로 가기, 탐색기, 아홉 언어의 라벨이 360px에 들어가는지를 검사한다.
6. 셸, Gradle 프로젝트, Kotlin을 고쳤으면 PR의 `android.yml` 결과를 본다. APK 빌드와 에뮬레이터 시험(`DemoProcessingTest`: 화면으로 데모 폴더를 룸 보정과 헤드폰 보정을 켠 채 처리하고 지운 출력을 복원)은 CI에서만 돈다. 이 기기에는 안드로이드 SDK가 없다. 실패하면 실행의 `android-emulator-evidence`(단계별 화면, `result.json`, `logcat.txt`)를 받아 본다.

아래는 안드로이드 작업에서 돌리지 않는다.

- **`cargo test --workspace` 전체와 워크스페이스 전체 Clippy.** 데스크톱 앱 크레이트와 녹음 백엔드까지 빌드한다. `rust.yml`이 PR마다 세 OS에서 돌리므로 로컬에서는 고친 크레이트만 본다.
- **Windows·macOS 전용 시험과 검사.** `impulcifer-sys-win`과 WASAPI의 시험은 `cfg(windows)`로 묶여 안드로이드에서 돌 것이 없고, PE 서브시스템·Velopack 패킹·macOS 서명은 릴리스 워크플로가 데스크톱 산출물에만 하는 검사다.
- **녹음 경로의 시험.** `impulcifer-audio-io`의 `native` 기능과 장치를 쓰는 하드웨어 시험은 이식 범위 밖이다.
- **Python 휠과 sdist**(`crates/impulcifer-python/tests`). 안드로이드 출하물이 아니다.
- **2.x 대비 성능 감사**(`docs/rust/perf/`). 같은 기기에서 2.x를 돌려 비교하는 감사인데 안드로이드에는 2.x를 올리지 않는다. 안드로이드에서 속도를 재야 하면 같은 기기에서 변경 전후의 3.x를 비교한다.
- **brir-3x를 로컬에서 돌리는 일과 그 해시를 안드로이드 출력에 맞대 보는 일.** 해시는 플랫폼 수학 라이브러리에 따라 달라지므로 CI(x86-64 리눅스)의 결과로는 안드로이드 출력을 판정할 수 없다. DSP를 건드리지 않은 이식 변경은 brir-3x를 CI에 맡기고(데스크톱 출력이 그대로인지 본다), 안드로이드 출력이 그대로인지 봐야 하면 같은 기기에서 변경 전후의 출력 해시를 비교한다.
- **화면을 고치지 않은 변경의 갤러리.** 볼 것이 없다. 갤러리는 Termux에서는 돌지 않고 proot 컨테이너에서 돈다(Python venv에 `playwright`를 깔고 `playwright install chromium-headless-shell`). 270장에 10분쯤 걸린다. 이 기기에서는 같은 트리를 두 번 그려도 PNG의 바이트가 같지 않으므로, 데스크톱 화면이 그대로인지는 그림의 해시가 아니라 갤러리의 검사와 요소 스냅숏(위치, 계산된 스타일, 상태)으로 본다.

## 수정 시 주의사항

`impulcifer.py`의 `main()`은 `**kwargs`를 받아 `core.pipeline.ProcessingConfig.from_kwargs()`로 전달하는 얇은 래퍼다(이슈 #113/#115 audit에서 기존의 32개 명시적 인자 시그니처를 통합). GUI의 `generate_brir()`/`gui.brir_args.build_brir_args`와 CLI(`create_cli`)가 인자 딕셔너리를 조립해 넘기며, `ProcessingConfig`에 없는 키(예: 폐기된 호환 플래그)는 `from_kwargs`가 무시한다. 따라서 파라미터의 정본 기본값은 `ProcessingConfig` 필드에만 존재하므로, 새 파라미터는 `ProcessingConfig`에 필드를 추가하면 CLI·GUI·파이프라인에 자동 반영된다. 실제 BRIR 파이프라인 단계 시퀀스는 `core.pipeline.BRIRPipeline._stage_table()`이 보유한다 — 단계별 게이트·진행률 스텝 수·메서드가 한 테이블에 있고, 진행률 총계도 같은 테이블에서 도출된다(이슈 #138 C1에서 510줄 `run()`을 분할). DSP 단계 헬퍼는 `core/pipeline_stages.py`에 있으며 `impulcifer.py`는 하위 호환 재export만 유지한다.

테스트 신호의 정본은 WAV(및 즉석 생성)다. 레거시 `.pkl` estimator 지원은 2.11.0에서 전면 삭제되었다(GUI/standalone에서는 `__main__` 불일치로 원래 동작하지 않던 죽은 기능) — `.pkl` 입력을 다시 추가하지 말 것. 스윕은 `ImpulseResponseEstimator(min_duration, fs)`로 결정론적으로 재생성되며 유효 길이는 이산 그리드(M×단위, 48kHz에서 약 3.08s)를 이룬다. 즉석 생성/사이드카(`test.wav`)는 `core/sweep_signal.py`, 녹음에서의 스윕 파라미터 복원(자동 감지)과 `auto`/`generate:<길이>s@<fs>` 스펙은 `core/sweep_detection.py` + `core/pipeline_stages.open_impulse_response_estimator`가 담당한다. `--test_signal` 미지정은 `auto`와 동일 체인(test.wav → 감지 → 번들 기본 wav)이다. `tests/test_sweep_signal.py`가 "즉석 생성 == 번들 WAV 비트 동일" 계약을, `tests/test_sweep_detection.py`가 그리드 스냅 복원을 고정한다.

`application/impulcifer_service.py`의 `bootstrap()`은 **임포트 경량이어야 한다**(WebView 첫 페인트가 이 응답을 기다린다). 버전은 `infra/version.py`(DSP 스택 무관), 스윕 프리셋 상수는 `core/constants.py`에서 가져온다 — bootstrap 경로에 `import impulcifer`나 `core.sweep_signal`(scipy 유발) 같은 무거운 임포트를 넣지 말 것. 무거운 DSP 임포트는 bootstrap이 띄우는 백그라운드 프리웜 스레드(`_start_dsp_prewarm`)가 미리 처리한다.

`core/recorder.py`의 `play_and_record()`는 `sd.play(blocking=True)` + `Thread.join()`으로 완전한 블로킹 함수다. 이 동작을 변경하지 말 것.

`magnitude_response()`(정본은 `core/audio_io.py`, `core/utils.py`는 재export)는 현재 검증된 NumPy `rfft` 기반 출력과 bit-identical해야 한다. full FFT 경로는 수치적으로 가까워도 BRIR 해시를 바꿀 수 있으므로, `test_magnitude_response_parity.py`가 이 verified 동작을 고정한다.

데모 WAV 파일(`data/demo/*.wav`)은 raw 바이너리로 repo에 포함되어 있다(약 55MB). 일반 `git clone`으로 받아진다. `.gitignore`가 demo 폴더를 기본 무시하면서 화이트리스트로 필요한 파일들만 통과시키므로, 새 데모 파일을 추가할 때는 `.gitignore`의 `!data/demo/...` 라인을 갱신해야 한다.

pywebview는 Nuitka 플래그에 명시적 include로 넣지 말 것 — `--include-module=webview`든 `--include-package=webview`든 Nuitka의 follow 패턴에 들어가 내장 pywebview 플러그인(타 플랫폼 백엔드 제외 결정)과 충돌하고 빌드가 FATAL로 죽는다("Conflict between user and plugin decision for module 'webview.platforms.android'", 로컬 빌드로 확인). 정적 `import webview` 체인(gui_main → impulcifer_webview)의 자동 추적과 플러그인/패키지 설정이 백엔드 모듈 선택·webview js/lib·pythonnet/clr_loader DLL 번들을 전부 처리한다. 단, 그 플러그인의 Windows 화이트리스트에는 pywebview 6.x가 요구하는 `webview.platforms.win32`가 누락되어 있어(업스트림 버그) 빌드 스크립트가 `build_scripts/patch_nuitka_pywebview.py`로 빌드 직전에 화이트리스트를 패치한다 — 이 패치를 제거하면 패키징된 Windows 앱이 기동 시 조용히 CTk로 폴백한다. `tests/test_nuitka_flags.py`가 이 불변식들을 고정한다.

Nuitka 빌드 플래그의 정본은 `build_scripts/nuitka_flags.py`다. 모든 빌드 진입점 — 릴리스 파이프라인(`.github/workflows/publish.yml`의 `build-windows`/`build-macos`/`build-linux` 잡)과 수동 빌드 워크플로(`build-linux.yml`, `build-macos.yml`) — 은 인라인 Nuitka 명령 없이 `python build_scripts/build_nuitka.py`를 호출하고, 이 스크립트가 `nuitka_flags.py`를 import하므로 플래그는 한 곳에서 동기화된다(이슈 #87 Phase 4에서 인라인 명령 제거 완료). 빌드 플래그를 추가/변경할 때는 `nuitka_flags.py`만 갱신하면 된다. `python build_scripts/nuitka_flags.py --platform linux --version X` 으로 정본 플래그 목록을 한 줄씩 출력해 비교에 활용할 수 있다.

`requirements.txt`와 `pyproject.toml`의 `[project] dependencies`는 동기화 상태를 유지해야 한다. 정본은 `pyproject.toml`이다.

ruff 설정은 `pyproject.toml`의 `[tool.ruff]` 섹션에 있다. `impulcifer.py`는 E402(import-not-at-top)가 의도적으로 면제되어 있다(`__version__` 계산이 import 전에 수행되는 구조).

## 작업 완료 규칙

코드 변경을 커밋하기 전에 아래 네 가지를 반드시 수행한다. 하나라도 누락하면 PR이 불완전한 상태로 올라가게 되므로, 체크리스트로 활용할 것.

### 1. GUI 문자열은 반드시 로컬라이제이션할 것

`gui/modern_gui.py`에 사용자에게 보이는 문자열(버튼 텍스트, 라벨, 메시지, 다이얼로그 등)을 추가하거나 변경할 때, 하드코딩 문자열을 직접 넣지 말고 반드시 i18n 키를 생성하여 `self.loc.get('키_이름')`으로 참조한다.

절차는 다음과 같다.

1. `i18n/locales/en.json`에 영어 키를 추가한다.
2. `i18n/locales/ko.json`에 한국어 번역을 추가한다.
3. 나머지 7개 파일(`de.json`, `es.json`, `fr.json`, `ja.json`, `ru.json`, `zh_CN.json`, `zh_TW.json`)에 최소한 영어 텍스트를 fallback으로 추가한다.
4. 코드에서 `self.loc.get('키_이름')`으로 참조한다.

키 네이밍은 기존 264개 키의 접두사 컨벤션을 따른다.

| 접두사 | 용도 | 예시 |
|--------|------|------|
| `label_` | GUI 라벨 | `label_host_api` |
| `button_` | 버튼 텍스트 | `button_browse` |
| `message_` | 다이얼로그/알림 메시지 | `message_recording_complete` |
| `section_` | 섹션 제목 | `section_audio_devices` |
| `checkbox_` | 체크박스 텍스트 | `checkbox_do_room_correction` |
| `option_` | 드롭다운 옵션 | `option_average` |
| `tab_` | 탭 이름 | `tab_recorder` |
| `error_` | 에러 메시지 | `error_file_not_found` |
| `tooltip_` | 툴팁 | `tooltip_bass_boost` |
| `dialog_` | 다이얼로그 제목 | `dialog_confirm_title` |
| `cli_` | CLI/로거 메시지 | `cli_creating_estimator` |

en.json과 ko.json의 키는 현재 264개로 완전히 일치한다. 이 동기화 상태를 유지해야 한다.

### 2. 런타임 변경 시 버전 bump를 포함할 것

3.x가 정식 라인이고 2.x는 유지보수 라인이다. 두 라인은 버전도 릴리스도 따로 간다(PyPI 프로젝트 `impulcifer-py313`은 같이 쓴다). **출하물에 영향을 주는 변경**이 포함된 PR에서는 해당 라인의 버전을 갱신한다. PyPI는 동일 버전의 재업로드를 허용하지 않는다.

- **3.x**: `crates/`, `apps/`, `Cargo.toml`·`Cargo.lock`, 3.x가 컴파일해 넣는 `i18n/locales/`, 번들하는 `data/sweep*`·`data/harman*`, `build_scripts/pack_velopack.ps1` → `Cargo.toml`의 `[workspace.package].version`(같은 값을 `apps/impulcifer-app/tauri.conf.json`의 `version`과 `Cargo.lock`의 워크스페이스 패키지에도 쓴다).
- **2.x**: `core/`, `autoeq/`, `impulcifer.py`, `gui/`, `i18n/`, `infra/`, `updater/`, 번들 자산, 의존성 등 2.x 출하물(2.x wheel / Nuitka 앱) → `pyproject.toml`의 `version`.

SemVer 규칙에 따라 갱신한다.

- PATCH 증가(예: 3.0.1 → 3.0.2): 버그 수정, 성능 개선, 내부 리팩토링
- MINOR 증가(예: 3.0.1 → 3.1.0): 새 기능 추가, 하위 호환 유지
- MAJOR 증가(예: 3.0.1 → 4.0.0): 하위 호환이 깨지는 변경

빌드 설정만(`.github/`, 빌드 워크플로 등) 변경한 경우, 문서(`*.md`, `docs/`)만 수정한 경우, 테스트(`tests/`, 크레이트의 `tests/`·`benches/`)만 추가/수정한 경우에는 버전 bump가 불필요하다.

**자동 릴리스와 자동 bump (안전망).** 두 릴리스 파이프라인 모두 `.github/scripts/release_gate.py`의 게이트로 시작한다. 한 라인의 마지막 릴리스는 태그 `v<버전>`이다.

- 현재 버전의 태그가 없으면(수동 bump) → 그 버전을 릴리스한다. MINOR/MAJOR는 이렇게 손으로 올린 것을 **그대로 존중**한다.
- 태그가 있고 그 뒤로 출하 파일이 바뀌었으면 → CI가 **PATCH를 자동 증가**하고 `[skip ci]` 커밋으로 master에 push한 뒤 릴리스한다. 사전 출시 버전(`3.1.0-alpha.1`)은 자동으로 올리지 않는다.
- 출하 파일이 바뀌지 않았으면(docs/CI/tests만) → bump도, PyPI publish도, 빌드도 **일어나지 않는다**(러너 절약).
- **3.x**는 master 머지 때마다 `release-3x.yml`이 이 게이트를 돈다. **2.x**는 master에 머지해도 배포되지 않는다 — 배포하려면 Actions에서 master를 대상으로 `publish.yml`을 실행한다(workflow_dispatch).

경로 판정의 정본은 `release_gate.py`의 `SHIP_3X`·`NOT_SHIPPED_3X`(3.x)와 `EXCLUDE`(2.x)이며, 동작은 `tests/test_release_gate.py`가 고정한다.

### 3. CHANGELOG에 변경사항을 기록할 것

작업이 완료되면 `CHANGELOG.md` 상단(헤더 설명문 바로 아래)에 새 항목을 추가한다. 기존 포맷을 따른다.

```
## X.Y.Z - YYYY-MM-DD
### 이모지 요약 제목

#### 이모지 카테고리
- **변경 내용 제목**: 상세 설명
```

카테고리별 이모지는 다음과 같다.

- ⚡ 성능 개선
- 🐛 버그 수정
- ⭐ 새로운 기능 / 개선
- 🔧 빌드 / 설정 변경

한국어로 작성하며, 하나의 PR에 여러 카테고리가 포함되면 각각 `####` 소제목으로 분리한다. 버전 bump를 했다면 해당 버전 번호를 사용하고, 버전 bump가 없는 변경(문서, 빌드 설정 등)이면 새 제목을 만들지 말고 가장 최근 버전 항목의 알맞은 범주에 항목을 덧붙인다. 같은 버전 제목을 두 번 쓰면 `tests/test_build_config.py`의 `test_changelog_versions_are_unique_and_date_ordered`가 실패한다.

출하 변경을 수동 bump 없이 릴리스해(3.x는 머지, 2.x는 수동 실행) CI가 PATCH를 자동 증가시킨 경우에는, 자동 bump 커밋이 git log 커밋 제목 기반의 최소 항목을 CHANGELOG에 자동 삽입한다(🔧 카테고리, "CI auto-bump" 명시). 이는 출하 추적용 placeholder이므로, 가능하면 PR에서 수동으로 bump + 의미 있는 CHANGELOG 항목을 직접 작성해 자동 삽입을 피하는 것이 좋다.

### 4. README.md 갱신 필요성을 확인하고 반영할 것

PR을 올리기 전에, 변경사항이 `README.md`의 내용과 관련이 있는지 조회하여 확인한다. 아래 항목에 해당하면 README를 실제로 갱신해야 한다.

- 새 기능이 추가되었는데 README에 설명이 없는 경우
- CLI 인자나 옵션이 추가/변경/제거되었는데 사용법 섹션이 맞지 않는 경우
- 의존성이 변경되었는데 설치 가이드의 요구사항이 맞지 않는 경우
- 지원 Python 버전 범위가 변경된 경우
- 설치 방법이나 실행 방법이 변경된 경우

README에 해당 사항이 없으면 갱신하지 않는다. 불필요한 변경은 diff를 오염시킬 뿐이다.

## PR 전 검증 절차

아래 3개 Tier를 순서대로 수행한다. Tier 1은 모든 커밋 전에, Tier 2는 PR 생성 전에, Tier 3는 런타임 코드 변경이 포함된 PR에서 수행한다. 안드로이드 이식 작업은 이 절차 대신 위의 '안드로이드 작업의 검증'을 따른다. GitHub CI(`test.yml`)가 Python 3.9~3.14에서 동일한 검증을 수행하지만, Claude Code 단계에서 먼저 잡는 것이 안전하다.

### Tier 1: 빠른 검증 (매 커밋 전)

구문 검사, 린트, 빠른 유닛 테스트를 순서대로 실행한다.

```bash
# 1-1. 구문 검사 (CI의 lint 잡에 대응)
python -m py_compile impulcifer.py
python -m py_compile core/*.py gui/*.py i18n/*.py infra/*.py updater/*.py

# 1-2. ruff 린트
ruff check . --output-format=github

# 1-3. 빠른 유닛 테스트 (slow 마커 제외)
pytest tests/test_suite.py -v -m "not slow"
```

`test_suite.py`는 마이크 편차 보정기 초기화/ILD 부호/게이트 길이/편차 수집/보정, IR 생성/피크 검출, 핵심 모듈 임포트 가능 여부, 필수 데이터 파일 존재, `pyproject.toml` 유효성, 버전 형식(semantic versioning)을 검증한다.

ruff는 CI에서 `continue-on-error: true`로 되어 있어 린트 실패가 PR을 블로킹하지 않지만, 가능한 한 경고를 해소하는 것이 좋다.

### Tier 2: 전체 테스트 (PR 생성 전)

```bash
# 2-1. 전체 테스트 스위트
pytest tests/ -v
```

Tier 1의 `test_suite.py` 외에 아래 테스트가 추가로 실행된다.

`test_magnitude_response_parity.py`는 `magnitude_response()`(정본 `core/audio_io.py`, `core/utils.py` 재export) 함수가 현재 검증된 NumPy `rfft` 경로와 bit-identical한 출력을 내는지 검증한다. even/odd 길이, 임펄스, sweep-like 신호에 대해 모두 확인한다. `core/audio_io.py`나 `core/utils.py`를 수정했다면 이 테스트가 가장 중요하다.

`test_virtual_bass.py`는 `_classify_speaker()`의 좌/우/중앙 분류, `_detect_polarity()`의 극성 감지, `_build_ild_shelf()`의 ILD 셸프 필터 생성, `apply_virtual_bass_to_hrir()`의 전체 플로우를 검증한다.

`test_parallel_processing.py`는 `parallel_map`, `parallel_process_dict`, `get_optimal_worker_count`, `is_free_threaded_available` 등 병렬 처리 함수의 정상 동작과 속도 회귀를 검증한다.

`test_integration.py`는 마이크 편차 보정의 전체 파이프라인(HRIR 생성 → 편차 수집 → 보정 적용 → 결과 검증)을 통합 테스트한다.

```bash
# 2-2. 모듈 임포트 검증 (CI의 test-imports 잡에 대응)
python -c "import impulcifer; print('impulcifer OK')"
python -c "from core.hrir import HRIR; print('core.hrir OK')"
python -c "from core.impulse_response import ImpulseResponse; print('core.impulse_response OK')"
python -c "from core.microphone_deviation_correction import MicrophoneDeviationCorrector; print('core.mic_dev OK')"
python -c "from i18n.localization import get_localization_manager; print('i18n OK')"
python -c "from infra.logger import get_logger; print('infra.logger OK')"
python -c "from updater.update_checker import UpdateChecker; print('updater OK')"
```

PortAudio가 설치된 환경이라면 `core.recorder`와 `gui.modern_gui` 임포트도 확인한다.

```bash
# 2-3. 의존성 동기화 확인
python -c "
import tomllib
with open('pyproject.toml', 'rb') as f:
    deps_toml = set(d.split('>=')[0].split('>')[0].strip().lower()
                    for d in tomllib.load(f)['project']['dependencies'])
with open('requirements.txt') as f:
    deps_req = set(l.split('>=')[0].split('>')[0].strip().lower()
                   for l in f if l.strip() and not l.startswith('#') and not l.startswith('-'))
if deps_toml != deps_req:
    print(f'pyproject.toml에만 있음: {deps_toml - deps_req}')
    print(f'requirements.txt에만 있음: {deps_req - deps_toml}')
else:
    print('OK: 의존성 목록 일치')
"
```

### Tier 3: 알고리즘 무결성 검증 (런타임 코드 변경 시)

코드 변경이 BRIR 출력에 영향을 주지 않는지 검증하는 절차다. `core/`, `autoeq/`, `impulcifer.py`를 수정한 PR에서는 반드시 수행한다. 빌드 설정 변경이나 리팩토링처럼 출력에 영향이 없어야 하는 PR에서도 수행을 권장한다.

#### Step 1: 데모 BRIR 생성

데모 데이터로 hesuvi.wav를 생성한다.

```bash
python impulcifer.py \
    --dir_path=data/demo \
    --test_signal=data/sweep-6.15s-48000Hz-32bit-2.93Hz-24000Hz.wav \
    --vbass --vbass_freq=250
```

기본값 경로도 함께 검증한다. 이 경로에는 기본 헤드폰 보정(`headphones.wav`)이 포함된다.

```bash
python impulcifer.py \
    --dir_path=data/demo \
    --test_signal=data/sweep-6.15s-48000Hz-32bit-2.93Hz-24000Hz.wav
```

출력 파일: `data/demo/hesuvi.wav`

#### Step 2: SHA-256 해시 비교

동일성 판정은 SHA-256 기반이다. 해시는 플랫폼(부동소수점/라이브러리)에 따라 달라지므로 절대값 baseline이 아니라 **같은 머신에서의 변경 전후 자기 비교**로 판정한다.

```bash
# 현재 브랜치 출력
sha256sum data/demo/hesuvi.wav

# 기준(master) 출력 — 작업 트리를 건드리지 않도록 임시 worktree 사용
git worktree add /tmp/brir-baseline origin/master
cd /tmp/brir-baseline && python impulcifer.py --dir_path=data/demo \
    --test_signal=data/sweep-6.15s-48000Hz-32bit-2.93Hz-24000Hz.wav \
    --vbass --vbass_freq=250
sha256sum data/demo/hesuvi.wav
cd - && git worktree remove --force /tmp/brir-baseline
```

주의: 로컬 `master` ref는 뒤처져 있을 수 있으므로 반드시 `origin/master`(또는 검증된 커밋 SHA)를 기준으로 하고, `git checkout master -- .` 같은 방식은 절대 쓰지 말 것(작업 트리를 오염시킨다).

CI의 `brir-integrity` job(`tests/test_brir_integrity.py`)도 같은 방식이다: 하나의 hardcoded 해시를 보지 않고, 같은 Ubuntu CPython 3.13 환경에서 기준 ref(`origin/master`)와 현재 브랜치의 `hesuvi.wav`를 모두 생성해 SHA-256으로 비교한다. 비교 대상은 기본값(헤드폰 보정 포함)과 `--vbass --vbass_freq=250` 두 경로다.

두 해시가 일치하면 무결성 확인 완료. 불일치하면 Step 3으로 진행한다.

의도적으로 알고리즘을 변경하여 출력이 달라져야 하는 PR에서는, 변경 전후의 차이를 Step 3의 주파수 응답 분석으로 문서화한다(CI는 상대 비교이므로 의도된 변경은 PR 설명에 근거를 남긴다).

#### Step 3: 주파수 응답 분석 (해시 불일치 시)

불일치가 발생하면, 채널별 주파수 응답을 1Hz 단위로 추출하여 비교한다.

**참조 파일 확보.** baseline 해시에 대응하는 hesuvi.wav를 무결성이 확인된 커밋(현재 master HEAD)에서 생성한다.

```bash
cp data/demo/hesuvi.wav /tmp/hesuvi_test.wav

git stash
git checkout master
python impulcifer.py \
    --dir_path=data/demo \
    --test_signal=data/sweep-6.15s-48000Hz-32bit-2.93Hz-24000Hz.wav \
    --vbass --vbass_freq=250
cp data/demo/hesuvi.wav /tmp/hesuvi_ref.wav

git checkout -
git stash pop
```

**주파수 응답 추출 및 비교.** 아래 스크립트로 두 파일의 차이를 분석한다.

```python
#!/usr/bin/env python3
"""hesuvi.wav 주파수 응답 비교 스크립트.

사용법:
    python compare_fr.py /tmp/hesuvi_ref.wav /tmp/hesuvi_test.wav
"""
import sys
import numpy as np
from scipy.io import wavfile
from scipy.fft import rfft, rfftfreq


def extract_fr(wav_path, freq_min=20, freq_max=20000):
    """WAV 파일에서 채널별 주파수 응답을 1Hz 해상도로 추출한다."""
    fs, data = wavfile.read(wav_path)
    if data.dtype == np.int16:
        data = data / 32768.0
    elif data.dtype == np.int32:
        data = data / 2147483648.0
    elif data.dtype != np.float32 and data.dtype != np.float64:
        data = data.astype(np.float64)

    n_channels = data.shape[1] if data.ndim > 1 else 1
    n_samples = data.shape[0]

    # 1Hz 해상도를 위해 최소 fs 샘플로 zero-pad
    n_fft = max(n_samples, fs)
    freqs = rfftfreq(n_fft, 1.0 / fs)
    mask = (freqs >= freq_min) & (freqs <= freq_max)
    target_freqs = freqs[mask]

    results = {}
    for ch in range(n_channels):
        ch_data = data[:, ch] if n_channels > 1 else data
        spectrum = rfft(ch_data, n=n_fft)
        magnitude_db = 20 * np.log10(np.abs(spectrum[mask]) + 1e-30)
        results[ch] = magnitude_db

    return target_freqs, results, fs, n_channels


def compare(ref_path, test_path, threshold_db=0.01):
    """두 hesuvi.wav의 주파수 응답을 비교하고 차이를 보고한다."""
    freqs_r, fr_r, fs_r, nch_r = extract_fr(ref_path)
    freqs_t, fr_t, fs_t, nch_t = extract_fr(test_path)

    if fs_r != fs_t:
        print(f"ERROR: 샘플레이트 불일치 (ref={fs_r}, test={fs_t})")
        return
    if nch_r != nch_t:
        print(f"ERROR: 채널 수 불일치 (ref={nch_r}, test={nch_t})")
        return

    # hesuvi.wav 채널 순서: FL_L, FL_R, FR_L, FR_R, FC_L, FC_R, ...
    speakers = ["FL", "FR", "FC", "BL", "BR", "SL", "SR"]
    sides = ["left", "right"]

    print(f"샘플레이트: {fs_r} Hz, 채널 수: {nch_r}")
    print(f"분석 범위: {int(freqs_r[0])}-{int(freqs_r[-1])} Hz (1Hz 해상도)")
    print(f"임계값: {threshold_db} dB\n")

    has_diff = False
    for ch in range(nch_r):
        diff = fr_t[ch] - fr_r[ch]
        max_diff = np.max(np.abs(diff))

        if max_diff > threshold_db:
            has_diff = True
            spk_idx = ch // 2
            side_idx = ch % 2
            spk = speakers[spk_idx] if spk_idx < len(speakers) else f"CH{spk_idx}"
            side = sides[side_idx]

            problem_mask = np.abs(diff) > threshold_db
            problem_freqs = freqs_r[problem_mask]

            if len(problem_freqs) > 0:
                freq_lo = int(problem_freqs[0])
                freq_hi = int(problem_freqs[-1])
                peak_idx = np.argmax(np.abs(diff))
                peak_freq = int(freqs_r[peak_idx])
                peak_diff = diff[peak_idx]

                print(f"[DIFF] {spk} {side}: 최대 {max_diff:.4f} dB 차이")
                print(f"       영향 범위: {freq_lo}-{freq_hi} Hz")
                print(f"       최대 편차 위치: {peak_freq} Hz ({peak_diff:+.4f} dB)")

                bands = [
                    ("저역 (20-250Hz)", 20, 250),
                    ("중저역 (250-1kHz)", 250, 1000),
                    ("중역 (1-4kHz)", 1000, 4000),
                    ("중고역 (4-8kHz)", 4000, 8000),
                    ("고역 (8-20kHz)", 8000, 20000),
                ]
                for name, lo, hi in bands:
                    band_mask = (freqs_r >= lo) & (freqs_r <= hi)
                    band_diff = diff[band_mask]
                    if len(band_diff) > 0 and np.max(np.abs(band_diff)) > threshold_db:
                        avg = np.mean(band_diff)
                        mx = np.max(np.abs(band_diff))
                        print(f"       {name}: 평균 {avg:+.4f} dB, 최대 {mx:.4f} dB")
                print()

    if not has_diff:
        print("모든 채널에서 차이가 임계값 이내입니다.")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        print("사용법: python compare_fr.py <reference.wav> <test.wav>")
        sys.exit(1)
    compare(sys.argv[1], sys.argv[2])
```

#### Step 4: 진단 가이드

주파수 응답 차이의 패턴에 따라 원인을 특정할 수 있다.

**전 대역 균일한 편차** (전체 주파수에서 동일한 dB 차이): 정규화 게인 변경. `core/hrir.py`의 `normalize()` 또는 `impulcifer.py`의 `target_level` 처리를 확인한다.

**20-250Hz 저역만 영향:** virtual bass 처리 변경. `core/virtual_bass.py`의 `apply_virtual_bass_to_hrir()` 파라미터(crossover 주파수, HP 필터, polarity 감지)를 확인한다.

**250-1000Hz 중저역:** 룸 보정이나 bass boost 처리. `core/room_correction.py`와 `impulcifer.py`의 `bass_boost_gain`, `bass_boost_fc`, `bass_boost_q` 인자를 확인한다.

**1k-8kHz 중역~중고역:** 헤드폰 보상 EQ 또는 `fr_combination_method` 변경. `autoeq/frequency_response.py`의 필터 계산이나 `specific_limit`/`generic_limit` 파라미터를 확인한다.

**8k-20kHz 고역:** 고역 EQ 또는 리샘플링 처리. `nnresample` 관련 코드나 `core/impulse_response.py`의 윈도우 함수를 확인한다.

**빗살(comb filter) 패턴** (주기적인 피크/딥): ITD(Interaural Time Delay) 정렬 변경. `core/hrir.py`의 ITD 계산/보정 로직을 확인한다.

**특정 채널만 영향:** 해당 스피커의 IR 처리 경로를 집중 확인한다. `core/constants.py`의 `SPEAKER_NAMES`, `SPEAKER_DELAYS` 매핑이 변경되었는지 살펴본다.

#### Step 5: 수정 및 재검증

원인을 특정했으면 해당 코드를 수정한 뒤, Step 1부터 다시 수행한다. SHA-256 해시가 기준 출력과 일치할 때까지 반복한다. compare_fr.py의 출력을 PR 코멘트나 커밋 메시지에 첨부하면 추적에 도움이 된다.

### 변경 유형별 필수 검증 범위

| 수정 대상 | Tier 1 | Tier 2 테스트 | Tier 3 |
|-----------|--------|--------------|--------|
| `core/audio_io.py`, `core/utils.py` | 필수 | `test_magnitude_response_parity.py` 필수 | 필수 |
| `core/hrir.py`, `impulcifer.py` | 필수 | 전체 | 필수 |
| `core/virtual_bass.py` | 필수 | `test_virtual_bass.py` 필수 | 필수 |
| `core/parallel_processing.py` | 필수 | `test_parallel_processing.py` 필수 | 불필요 |
| `autoeq/` | 필수 | 불필요 | 필수 |
| `gui/` | 필수 | 모듈 임포트 검증 | 불필요 |
| `i18n/` | 필수 | 모듈 임포트 검증 | 불필요 |
| 빌드 설정만 | 필수 | 불필요 | 권장 |
| 의존성 변경 | 필수 | 전체 + 동기화 확인 | 권장 |

## GitHub 작업 도구

이 개발 환경에는 GitHub CLI(`gh`)가 설치되어 있고 `github.com` 계정 인증도 완료되어 있다. Issue 생성·조회·댓글, PR 생성·조회·댓글, Actions 상태·로그 확인 등 GitHub 작업은 브라우저나 Computer Use 자동화보다 `gh` CLI를 우선 사용한다(`gh issue ...`, `gh pr ...`, `gh run ...`). `gh`로 지원되지 않는 작업임을 확인한 경우에만 다른 수단을 사용한다.

## PR push 이후 CI 감시 및 회귀 대응

`git push` 후 작업이 끝났다고 보고하지 말 것. 로컬 검증이 통과해도 CI에서만 재현되는 회귀가 있으므로, 푸시 직후 CI 결과까지 확인하고 실패가 있으면 같은 세션에서 후속 커밋으로 수정한 뒤 다시 그린이 될 때까지 따라간다.

### 감시 절차

푸시 직후 다음 명령으로 PR의 모든 체크가 끝날 때까지 기다린다.

```bash
gh pr checks <PR번호> --watch --fail-fast
```

`--fail-fast`는 한 체크가 실패하는 즉시 종료시켜 빠르게 다음 단계(수정)로 넘어가게 한다. 비대화 환경에서는 30초 폴링 루프로도 같은 효과를 낼 수 있다.

```bash
prev=""
while true; do
  s=$(gh pr checks <PR번호> --json name,bucket 2>/dev/null || echo "[]")
  cur=$(echo "$s" | jq -r '.[] | select(.bucket!="pending") | "\(.name): \(.bucket)"' | sort)
  comm -13 <(echo "$prev") <(echo "$cur")
  prev=$cur
  echo "$s" | jq -e 'all(.bucket!="pending")' >/dev/null && break
  sleep 30
done
```

### 실패 시 대응

macOS 잡이 러너를 받지 못해 취소된 것(체크 주석 "The job was not acquired by Runner of type hosted")은 코드 실패가 아니다. `runner-retry.yml`이 그 실행의 실패한 잡만 최대 50번 다시 돌리므로, 손으로 다시 돌리지 말고 그 워크플로의 실행을 지켜봐야 한다(손으로 돌린 것도 GitHub의 50번 한도에 들어간다). 50번을 다 쓰면 그 워크플로가 실패로 끝나니, 그때부터는 사람이 판단할 일이다. macOS 잡이 있는 워크플로를 새로 만들면 이름을 `runner-retry.yml`의 `workflows` 목록에 넣어야 한다(`tests/test_runner_retry.py`가 확인한다).

CI 실패가 보고되면 다음 순서로 대응한다.

1. **실패한 체크의 로그를 끝까지 읽는다.** `gh run view <run-id> --log-failed` 또는 체크 페이지의 stdout/stderr를 받아온다. 첫 번째 traceback / assertion 메시지뿐 아니라 그 위 컨텍스트까지 본다.
2. **로컬에서 재현되는지 확인한다.** 같은 테스트를 동일한 환경 변수와 함께 돌려본다. Windows에서는 `tests/test_brir_integrity.py`처럼 Linux/Python 3.13만 동작하도록 skipif가 걸린 테스트가 있으므로, 재현이 안 되면 CI 환경 의존성을 의심한다.
3. **회귀 원인을 코드 차원에서 특정한다.** "테스트가 깐깐해서"라고 결론 내리지 말 것. 거의 모든 경우 진짜 회귀(미처 인지하지 못한 사이드이펙트)다. 특히 `core/cli_builder.py`가 `core/pipeline.py`의 dataclass field default를 그대로 argparse default로 옮긴다는 점에 주의한다 — `ProcessingConfig` field의 default를 만지면 CLI default 동작이 바뀌고 BRIR 해시가 깨진다.
4. **수정은 같은 PR에 후속 커밋으로 올린다.** 별도 PR을 만들지 말고, 같은 브랜치에 fixup commit을 올린 뒤 다시 CI를 따라간다. 커밋 메시지에 실패한 체크 이름과 원인을 한 줄로 적어둔다.
5. **CHANGELOG도 같이 갱신한다.** 회귀 원인과 수정 방향이 처음 PR에 적힌 의도와 다르다면, CHANGELOG의 해당 항목을 새 의도에 맞게 다시 쓴다(잘못 적힌 채로 release되는 것을 막기 위해).

### "작업 완료" 기준

다음 셋이 모두 충족될 때만 보고한다.

- 로컬 Tier 1+2(런타임 변경이면 + Tier 3) 통과
- `gh pr checks <PR번호>`의 모든 required 체크가 `pass`
- `gh pr view <PR번호> --json mergeStateStatus`가 `CLEAN` 또는 `UNSTABLE`(non-required 체크만 실패) 상태

체크가 `pending`/`queued`인 상태로 보고하지 말 것 — 사용자가 추가로 모니터링해야 할 짐이 된다.

**이 저장소에서는 CI가 리뷰를 대신한다.** 위 셋이 충족되고 열린 리뷰 스레드가 없으면 사람의 리뷰나 승인을 기다리지 않고 머지한다(저장소 관례대로 머지 커밋). 리뷰 봇(Codex 등)의 지적은 반영하거나 답한 뒤 스레드를 닫는다. 출력을 일부러 바꾸는 PR은 `brir-change` 라벨을 달고 PR 설명에 근거를 적은 뒤에 머지한다. 이 라벨이 붙으면 brir-3x의 기준 비교가 경고로 바뀌기 때문이다. 화면이나 문자열 카탈로그를 바꾼 PR에서 갤러리 워크플로(`ui-gallery-3x.yml`, `webview-gallery.yml`)가 여는 리뷰 이슈는 머지를 막지 않지만, 그 이슈의 링크를 사용자에게 보고해 화면을 따로 볼 수 있게 한다. 3.x 갤러리는 이슈가 둘이다(데스크톱 화면과 안드로이드 화면). 스크린샷은 이슈 본문에 그림으로 들어가야 한다. 한 이슈의 장수가 늘어 본문 길이 한도를 넘으면 스크립트가 링크 목록으로 바꾸는데, 유지보수자는 링크를 하나씩 여는 방식으로는 검토하지 않는다. 그렇게 되기 전에 갤러리를 더 나눈다. `webview-gallery` 브랜치와 리뷰 이슈에는 최신 갤러리만 남는다(이번 실행과 아직 열린 다른 PR의 최신 실행, `.github/scripts/gallery_publish.py`). 워크플로가 실행마다 이 브랜치를 부모 없는 커밋 하나로 새로 만들기 때문이며, 이력을 쌓는 방식으로 되돌리지 않는다. 머지한 뒤에는 아래 "master 머지 후 릴리스 파이프라인 확인"을 따른다.

## 빌드 / 릴리스 파이프라인

Nuitka standalone 빌드의 엔트리포인트는 `gui_main.py`다. `pyproject.toml`의 `[project.scripts]`에 정의된 콘솔 스크립트(`impulcifer`, `impulcifer_gui`, `impulcifer_gui_legacy`)는 pip 설치 전용이며 standalone 빌드와 무관하다.

릴리스 파이프라인은 둘이다. 3.x(정식)는 `.github/workflows/release-3x.yml`이 master push마다 자동으로, 2.x(유지보수)는 `.github/workflows/publish.yml`이 Actions에서 수동 실행(workflow_dispatch)할 때만 낸다. 둘 다 `release_gate.py` 게이트(`--product 3x` / `--product 2x`, 규칙은 위 "2. 런타임 변경 시 버전 bump")로 시작한다.

```
master push → release-3x.yml (3.x)
  └─ gate           : 태그 v<워크스페이스 버전> 대조 → release / PATCH 자동 bump / 중단
  └─ build-windows  : cargo build + Velopack 패킹 → upgrade-windows (최신 2.x 설치본에 3.x 적용 스모크)
  └─ build-macos / build-linux : Tauri 번들 + 업데이터 서명
  └─ wheels         : 3 OS abi3 휠 + sdist
  └─ create-release : GitHub Release v<버전> (latest.json, releases.win.json, SHA256SUMS.txt)
  └─ publish-pypi   : (create-release 뒤) PyPI 발행 — environment: PyPI (OIDC). impulcifer_gui가 같은 버전의 릴리스 앱을 받으므로 릴리스가 먼저 있어야 한다

수동 실행 → publish.yml (2.x)
  └─ gate           : 태그 v<pyproject 버전> 대조 → release / PATCH 자동 bump / 중단
  └─ publish-pypi   : wheel 빌드 + PyPI 발행 — environment: PyPI (OIDC)
  └─ build-*        : (publish-pypi 성공 후에만) Windows/macOS/Linux Nuitka 빌드
  └─ create-release : GitHub Release v<버전> (make_latest: false)
  └─ publish-aur    : AUR impulcifer-py313-bin
```

핵심 불변식:

- **워크플로 파일명을 유지해야 한다.** PyPI Trusted Publisher가 OIDC를 워크플로 파일명 + `environment: PyPI`에 바인딩하고 `publish.yml`과 `release-3x.yml`이 모두 등록돼 있으므로, 어느 쪽이든 이름을 바꾸면 pypi.org 설정을 함께 갱신하지 않는 한 발행이 깨진다.
- **`/releases/latest`는 3.x 몫이다.** 3.x 정식 설치본은 여기서 업데이트를 받고, 2.x 설치본도 여기서 3.x를 받아 올라간다. `publish.yml`의 GitHub Release는 `make_latest: false`를 유지할 것 — 빼면 2.x 수동 릴리스가 3.x 설치본의 업데이트 경로를 가로챈다.
- **게이트가 릴리스하지 않으면 뒤 잡은 모두 건너뛴다.** 모든 post-gate 잡은 명시적 `if: needs.gate.outputs.should_release == 'true'`를 유지하고 `always()`/`!cancelled()`를 쓰지 말 것. 2.x 빌드는 PyPI 발행 성공 후에만 돈다(`build-*` 잡의 `needs: publish-pypi`).
- `gate`의 auto-bump 커밋은 `[skip ci]`를 달아 push하므로 파이프라인이 재트리거되지 않는다(무한 루프 방지). 후속 잡은 bump 커밋 SHA(`release_sha`)를 checkout한다. 자동 bump는 master에서만 한다 — 다른 브랜치를 대상으로 실행하면 bump가 필요한 순간 게이트가 실패한다.
- 게이트 결정 로직은 `.github/scripts/release_gate.py`(순수 함수와 두 워크플로의 트리거는 `tests/test_release_gate.py`로 고정), 2.x 빌드 플래그는 `build_scripts/nuitka_flags.py`가 정본이다.

`build-linux.yml`·`build-macos.yml`은 `workflow_dispatch`/`workflow_call` 전용 수동 단일-플랫폼 2.x 빌드 도구로, master push에 자동 실행되지 않는다(러너 낭비 없음).

### master 머지 후 릴리스 파이프라인 확인

PR이 master에 머지되면 `release-3x.yml`이 돈다. 3.x 출하 변경이 포함된 PR을 머지한 뒤에는 그 실행 결과까지 확인한다 — `gate`가 의도대로 release/bump를 판정했는지, auto-bump가 발생했다면 master에 `chore(release): auto-bump 3.x ...` 커밋이 올라왔는지, 세 OS 빌드·업그레이드 검사·PyPI 발행·GitHub Release가 통과했는지 본다. 3.x 출하 변경이 없는 PR이면 `gate`가 `should_release=false`로 끝나고 나머지 잡은 skip되는 것이 정상이다. 2.x 변경은 머지만으로는 배포되지 않는다. 배포가 필요하면 master를 대상으로 `publish.yml`을 실행하고 같은 방식으로 확인한다.
