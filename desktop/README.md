# Papercast 데스크톱 앱

macOS에서 `Papercast` 창 하나를 열고 [정보 구조의 A~E 구역](../docs/design/ia.md#2-메인-창-구역)을 이름표로 표시해요. 기본 창 크기는 1280×800이고, 최소 크기는 700×500이에요.

## GPUI

- Zed `main` 커밋 [`ce8287d2db6a529656c58b26161187b499652caf`](https://github.com/zed-industries/zed/commit/ce8287d2db6a529656c58b26161187b499652caf) (2026-12-06). `gpui`와 macOS 실행에 필요한 `gpui_platform`을 같은 커밋에 고정해요.
- macOS 기본 글꼴 렌더링에는 `gpui_platform`의 `font-kit` 기능을 사용해요.
- Zed 자체 개발 툴체인은 Rust 1.100.0을 지정하고, 이 워크스페이스는 `stable`을 사용해요.
- 이 커밋은 macOS 27.2.1의 Rust 1.100.1과 Xcode 27.2에서 아래 점검 명령을 모두 통과하고 창이 열리는 것을 확인해 고정했어요.
- GPUI를 올릴 때는 별도 이슈에서 두 의존성의 `rev`를 같은 값으로 바꾸고 다시 점검해요.

## 앱 구조와 테마

`app/src/`는 모듈 하나가 하나의 역할을 맡아요. 후속 이슈는 자기 파일만 채우면 돼요(아래 표의 `slot`).

| 모듈 | 역할 |
|---|---|
| `theme.rs` | 디자인 토큰: 색 세트 3개(ink·metro·celadon) × 라이트/다크, 글꼴·글자 크기·간격·모서리 상수, 현재 테마(`Theme`, GPUI 전역) |
| `ui.rs` | `Shell`: 구역 조립, 라우트·레일 접기·큐 열림 상태, 단축키 핸들러 |
| `layout.rs` | 구역 치수 상수와 좁은 창 규칙 `Layout::for_width(폭, 레일 수동 선택, 큐 열림)` |
| `route.rs` | `Route`(추천·라이브러리·프롬프트·설정). ⌘1~4 = 레일 순서. 상세 화면은 variant로 추가 |
| `actions.rs` | GPUI 액션과 키 바인딩(컨텍스트 `"Shell"`) |
| `areas/top_bar.rs` | A 상단 바(`TopBar` 엔티티) — 상태 칩·사용률 자리는 pc-xmi.9 |
| `areas/rail.rs` | B 레일 (⌘1~4, 접기) |
| `areas/queue.rs` | D 큐 사이드바(`QueuePanel` 엔티티)와 가장자리 탭 — 내용은 pc-xmi.8 |
| `areas/mini_player.rs` | E 미니 플레이어 — pc-xmi.13, `Shell.mini_player_visible`이 켜질 때만 보임 |
| `views/*.rs` | C 본문. 파일마다 화면 하나(상태를 가진 화면은 `Library`·`SettingsView` 엔티티이고 `AppState`를 받음, 지금은 "준비 중"): `library.rs` pc-xmi.10, `settings.rs` pc-xmi.11 |
| `widgets.rs` | 공용 위젯(단계 점, 상태 칩, 버튼, 순번 배지) |
| `settings.rs` · `state.rs` | 화면 모양 설정(색 세트·밝기), 앱 상태 |
| `menu_bar.rs` | 메뉴 막대(후속) |

**좁은 창 규칙**(폭은 렌더마다 `window.viewport_size()`로 판단): 폭 ≥ 1100은 레일(160)+본문+큐(320). 800~1100은 큐가 오른쪽 가장자리 탭(24)으로 접히고 탭이나 ⌘⇧B로 본문 위에 겹쳐 열려요. 800 미만은 레일이 아이콘만(48). 레일 접기 버튼·⌘B로 고른 수동 선택이 폭 규칙보다 우선해요.

**단축키**(⌘B·⌘⇧B 포함 사용자 확정 2026-12-06): ⌘K 검색, ⌘N 논문 넣기, Space 재생/정지, ⌘, 설정, ⌘1~4 이동, ⌘B 레일, ⌘⇧B 큐. Space는 `"Shell"` 컨텍스트에만 걸어, 텍스트 입력에 포커스가 있으면 입력이 먼저 받아요.

- 라이브러리에서 [가져오기]를 누르면 가지고 있는 오디오·리뷰 파일을 추가할 수 있어요. PDF는 선택이에요. 추가한 항목은 **가져옴**으로 표시해요. 오디오만 추가한 항목은 듣기 전용이고, 리뷰만 추가한 항목은 상세에서 대본·오디오 제작을 이어갈 수 있어요.
- 라이브러리 목록과 상세에서 오디오의 듣기 상태를 볼 수 있어요. 이미 듣기 시작한 에피소드는 일꾼이 저장한 위치에서 [이어서 듣기]로 재생할 수 있어요.
- 값은 [프로토타입](../docs/design/prototype/index.html)의 팔레트 CSS를 그대로 옮겼어요. 웹 전용 효과(blur, 그림자)는 옮기지 않았어요.
- 화면에서는 `cx.global::<Theme>().colors()`로 색을 읽어요. 색을 바꿀 때는 `Theme::set(cx, palette, mode)` 하나만 불러요. 밝기 `System`은 GPUI의 `cx.window_appearance()`로 정하고, 시스템 라이트/다크가 바뀌면 `Shell`이 `observe_window_appearance`로 다시 정해요. 라이트·다크로 고정하면 `cx.set_window_appearance`로 창 테두리도 맞춰요.
- 상태색(running·done·wait·fail)은 항상 아이콘+글자와 함께 써요.
- 노선도(line) 구조 테마는 이번 범위가 아니에요.

## 앱 상태

모든 화면이 같은 `AppState`(GPUI 엔티티, `app/src/state.rs`)를 읽고 써요. `Shell`이 들고 있고, 바뀌면 화면이 다시 그려져요.

- 필드: `items`(큐), `status`(일꾼·엔진 사용량), `events`(최근 200개), `error`(마지막 새로고침 실패 문구), `settings`, `source`(`Real` 또는 `Sample`).
- 5초마다 `papercast-cli list`와 `status`를 백그라운드에서 읽어요. 바로 읽으려면 `refresh(cx)`.
- 데이터를 바꾸는 화면은 `with_cli(cx, job, done)`을 써요. `job`은 UI 스레드 밖에서 CLI로 실행되고(호출은 한 번에 하나씩), `done`이 UI 스레드에서 결과를 받아요. 실패 문구는 `done`에서 `error`에 넣어요.
- 설정은 `update_settings(settings, cx)`: 테마까지 바로 바꾸고 `config set ui.palette`/`ui.mode`로 저장해요. 시작할 때 `config get`으로 불러와요.
- **목소리(TTS)**에서 Qwen3 또는 Supertonic 3 (릴리·제임스)를 고르고, 합성 속도를 0.80–1.50배로 조절해요(기본 1.00배). **샘플 듣기**를 누르면 현재 값으로 로컬에서 샘플을 만들고, 재생 중인 에피소드는 일시 정지해요.
- `push_event(event)`: 상단바가 일꾼 이벤트를 이어 붙일 자리예요(`Service`는 아직 시작하지 않아요).
- CLI는 `~/Library/Application Support/PapercastApp/app.json`의 `cli_path`, `PAPERCAST_CLI`, `~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, 로그인 셸의 PATH, 현재 PATH 순서로 찾아요. 못 찾으면 실제 데이터 모드를 유지하고 라이브러리와 설정에서 설치 방법과 다시 찾기 버튼을 보여 줘요. `PAPERCAST_HOME`은 일꾼 데이터 위치이며, 샘플 데이터는 `PAPERCAST_DATA=sample`일 때만 써요.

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

## 오디오 재생

[`papercast-audio`](audio/)는 Rodio 0.23의 출력 장치와 Symphonia 0.5의 AAC/MP4 디코더를 사용해요. 실제 Qwen3 POC 에피소드(12분 4.52초, 24 kHz 모노 AAC)에서 기본 출력 장치를 열고 재생, 일시정지, 1.5배속, 앞뒤 이동, 끝으로 이동한 뒤 다시 재생을 확인했어요.

`Player::open(path)`는 기본 출력 장치를 열고 일시정지 상태로 시작해요. `play()`, `pause()`, `seek(Duration)`, `set_speed(f32)`, `position()`, `duration()`을 제공해요. 위치는 배속과 관계없이 원본 파일의 시간으로 표시해요. 길이는 메타데이터에서 얻을 수 있으면 `Some(Duration)`을 반환해요. 배속 범위는 0.5~2.0이고, 배속을 바꾸면 음높이도 바뀌어요.

### 30분 파일에서 위치 이동

macOS 27.2.1 arm64와 Rust 1.100.1에서 일꾼과 같은 `afconvert -f m4af -d aac -b 64000` 설정으로 만든 30분 0.11초 AAC 파일(11.4 MB)을 썼어요. 일시정지 상태에서 27분으로 이동한 뒤 3분으로 돌아올 때의 호출 시간을 한 번씩 측정했어요. 출력 장치 버퍼와 Bluetooth를 거쳐 들리기까지의 시간은 별도로 측정하지 않았어요.

| 방법 | 결과 | 27분 / 3분 이동 | 의존성·빌드 |
|---|---|---:|---|
| Rodio `Player::try_seek` (0.23의 재생 제어 API) | 앞뒤 이동 성공. 재생 제어 API의 위치는 배속이 반영된 시간이고, 재생 큐가 비면 이동 요청이 적용되지 않아요. | 37.6 / 39.8 ms | 두 방법이 같은 의존성을 사용해요. 직접 의존성은 Rodio 1개이고, arm64 macOS 런타임 의존성은 전이 의존성을 포함해 42개예요. 캐시된 소스로 빈 빌드 디렉터리에서 스모크 바이너리까지 빌드하는 데 8.55초가 걸렸어요. |
| 파일 디코더를 이동한 뒤 같은 출력 장치에 재등록 | 채택. 일시정지와 배속을 유지하고, 재생이 끝난 뒤에도 탐색할 수 있어요. | 2.8 / 2.6 ms | 위와 같아요. |

이동할 때 파일을 다시 열어 헤더를 읽으므로 파일이 이동하거나 지워지면 오류가 나요. 출력 장치가 바뀌었을 때 자동으로 다시 연결하는 동작은 후속 앱 연결에서 검증해야 해요.

장치 없이 WAV 디코딩과 위치 계산을 확인하려면 `desktop/`에서 `cargo test -p papercast-audio`를 실행해요. 로컬 AAC m4a의 길이·앞뒤 이동·이동 뒤 샘플 디코딩은 아래 명령으로 확인해요.

```sh
PAPERCAST_TEST_M4A=/absolute/path/to/episode.m4a \
  cargo test -p papercast-audio --test decoding m4a_duration_and_seek -- --ignored --nocapture
```
