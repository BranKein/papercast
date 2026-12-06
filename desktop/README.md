# Papercast 데스크톱 앱

macOS에서 `Papercast` 창 하나를 열고 [정보 구조의 A~E 구역](../docs/design/ia.md#2-메인-창-구역)을 이름표로 표시해요. 기본 창 크기는 1280×800이고, 최소 크기는 800×480이에요.

## GPUI

- Zed `main` 커밋 [`ce8287d2db6a529656c58b26161187b499652caf`](https://github.com/zed-industries/zed/commit/ce8287d2db6a529656c58b26161187b499652caf) (2026-12-06). `gpui`와 macOS 실행에 필요한 `gpui_platform`을 같은 커밋에 고정해요.
- macOS 기본 글꼴 렌더링에는 `gpui_platform`의 `font-kit` 기능을 사용해요.
- Zed 자체 개발 툴체인은 Rust 1.100.0을 지정하고, 이 워크스페이스는 `stable`을 사용해요.
- 이 커밋은 macOS 27.2.1의 Rust 1.100.1과 Xcode 27.2에서 아래 점검 명령을 모두 통과하고 창이 열리는 것을 확인해 고정했어요.
- GPUI를 올릴 때는 별도 이슈에서 두 의존성의 `rev`를 같은 값으로 바꾸고 다시 점검해요.

## 앱 구조와 테마

`app/src/`는 모듈 하나가 하나의 역할을 맡아요. 화면이 늘면 `ui.rs`의 `Shell`(A~E 구역 틀) 아래에 화면별 모듈을 하나씩 더해요.

| 모듈 | 역할 |
|---|---|
| `theme.rs` | 디자인 토큰: 색 세트 3개(ink·metro·celadon) × 라이트/다크, 글꼴·글자 크기·간격·모서리 상수, 현재 테마(`Theme`, GPUI 전역) |
| `ui.rs` | `Shell`: 테마 색으로 A~E 구역을 그림 |
| `settings.rs` · `state.rs` | 화면 모양 설정(색 세트·밝기), 앱 상태 |
| `menu_bar.rs` | 메뉴 막대(후속) |

- 값은 [프로토타입](../docs/design/prototype/index.html)의 팔레트 CSS를 그대로 옮겼어요. 웹 전용 효과(blur, 그림자)는 옮기지 않았어요.
- 화면에서는 `cx.global::<Theme>().colors()`로 색을 읽어요. 색을 바꿀 때는 `Theme::set(cx, palette, mode)` 하나만 불러요. 밝기 `System`은 GPUI의 `cx.window_appearance()`로 정하고, 시스템 라이트/다크가 바뀌면 `Shell`이 `observe_window_appearance`로 다시 정해요. 라이트·다크로 고정하면 `cx.set_window_appearance`로 창 테두리도 맞춰요.
- 상태색(running·done·wait·fail)은 항상 아이콘+글자와 함께 써요.
- 노선도(line) 구조 테마는 이번 범위가 아니에요.

## gpui-component 시험 결과 (2026-12-06, pc-xmi.3): 쓰지 않음

[longbridge/gpui-component](https://github.com/longbridge/gpui-component)를 임시 크레이트(저장소 밖)에서 시험했어요. 이 저장소의 `Cargo.toml`은 바꾸지 않았어요.

- **빌드**: 우리 GPUI 커밋에서는 안 돼요. 0.5.1은 컴파일 오류 120개, 0.12.0은 자체 GPUI 스냅샷(`gpui-pre` 0.3.15, 11/29 Zed)을 써서 우리 `gpui`/`gpui_platform` git 의존성과 같이 쓸 수 없어요. 그 스냅샷으로 통째로 갈아 끼우면 빌드되고 창도 떠요.
- **덮어쓰기**: 갈아 끼운 경우 `Theme::update`로 색·글꼴·모서리를 우리 값으로 바꿀 수 있어요. 다만 색 토큰이 ~200개라 우리 18개를 모두 대응시켜야 하고, 기본 모양이 shadcn풍이에요.
- **비용**(릴리스): 빌드 60초 → 103초, 실행 파일 10.8MB → 21.1MB.
- **판정**: 쓰지 않고 위젯은 직접 만들어요. GPUI를 올리게 되면 그때 다시 볼 수 있어요.

## 실행과 점검

```sh
cd desktop
cargo run -p papercast-desktop
```

이 Mac에서 `cargo`를 찾지 못하면 실행할 셸에서 `export PATH=/etc/profiles/per-user/yhkim/bin:$PATH`를 적용해요.

`desktop/`에서 다음 명령을 실행해요.

```sh
cargo fmt --check && cargo clippy -- -D warnings && cargo test && cargo build -p papercast-desktop
```

## 알려진 제약

- 첫 빌드에는 Zed Git 저장소와 Cargo 의존성을 받을 네트워크 연결이 필요해요.
- Xcode의 별도 Metal Toolchain 구성요소가 없는 환경에서 빌드할 수 있도록 GPUI의 `runtime_shaders` 기능을 사용해요. 셰이더는 앱 실행 중에 컴파일돼요.
- 메뉴 막대 아이콘과 창을 닫은 뒤에도 동작하는 백그라운드 서비스는 후속 작업이에요.

## 백그라운드 서비스

[`desktop/service`](service/)는 일꾼 프로세스를 실행하고 JSON 줄 이벤트를 전달해요. 기본 6시간 간격의 실행과 수동 실행, 중지, 시간 초과를 관리해요. 앱과 연결하는 작업은 후속 이슈에서 진행해요.

`desktop/`에서 아래 명령으로 서비스 크레이트를 점검해요.

```sh
cargo fmt --check && cargo clippy --locked -p papercast-service -- -D warnings && cargo test --locked -p papercast-service
```
