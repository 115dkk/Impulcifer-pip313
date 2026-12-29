# 고친 업스트림 크레이트

네이티브 화면이 쓰는 GPUI 0.3.0에 Coy의 수정을 적용한 사본이다(ADR 0024 10항). `.cargo/config.toml`의 `[patch.crates-io]`가 이 사본을 쓰게 한다. 워크스페이스의 멤버가 아니므로 이 저장소의 lint와 unsafe 게이트는 적용되지 않는다.

- **출처:** [115dkk/Coy](https://github.com/115dkk/Coy) `f47af5d224a96967facfc4fb8dd18e724203c22a`의 `native/desktop/vendor/`
- 바뀐 곳은 소스에 `// Coy:`로 표시되어 있고, 이유와 측정은 Coy의 `native/desktop/vendor/README.md`에 있다.

| 폴더 | 릴리스 | 라이선스 | 이 앱에 필요한 수정 |
|---|---|---|---|
| `gpui` | `gpui` 0.3.0 | Apache-2.0 | 한국어 줄바꿈을 어절 단위로, 파일 선택 창에서 파일 종류 고르기 |
| `gpui_platform_windows` | `gpui_platform_windows` 0.3.0 | Apache-2.0 | 앱이 넣은 글꼴로 없는 글자 대신하기, 파일 종류, 클립보드 |
| `gpui_platform_linux` | `gpui_platform_linux` 0.3.0 | Apache-2.0 | X11과 Wayland의 한글 입력, 파일 종류 |
| `unicode-linebreak` | `unicode-linebreak` 0.1.5 | Apache-2.0 | 한국어 줄바꿈 (GPUI Kit이 쓰는 쪽) |
| `zed-xim-parser` | `zed-xim-parser` 0.3.0 | MIT | fcitx5의 오류 코드를 만나도 입력기 연결 유지 |

`gpui`의 Windows 매니페스트(`resources/windows/gpui.manifest.xml`)에서는 `SegmentHeap`을 뺐다. 이 매니페스트가 앱의 유일한 매니페스트이고, 같은 실행 파일로 도는 타우리 화면의 메모리 할당 방식까지 바꾸기 때문이다. Coy에는 없는 이 저장소만의 차이다.

그 밖에는 여기서 직접 고치지 않는다. 고칠 것이 있으면 Coy에서 고친 뒤 다시 복사하고 위의 커밋을 바꾼다. 새 GPUI로 올릴 때도 Coy와 같은 버전으로 함께 올린다.
