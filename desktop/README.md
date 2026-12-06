# Papercast 데스크톱 앱

macOS에서 `Papercast` 창 하나를 열고 [정보 구조의 A~E 구역](../docs/design/ia.md#2-메인-창-구역)을 이름표로 표시해요. 기본 창 크기는 1280×800이고, 최소 크기는 800×480이에요.

## GPUI

- Zed `main` 커밋 [`ce8287d2db6a529656c58b26161187b499652caf`](https://github.com/zed-industries/zed/commit/ce8287d2db6a529656c58b26161187b499652caf) (2026-12-06). `gpui`와 macOS 실행에 필요한 `gpui_platform`을 같은 커밋에 고정해요.
- macOS 기본 글꼴 렌더링에는 `gpui_platform`의 `font-kit` 기능을 사용해요.
- Zed 자체 개발 툴체인은 Rust 1.100.0을 지정하고, 이 워크스페이스는 `stable`을 사용해요.
- 이 커밋은 macOS 27.2.1의 Rust 1.100.1과 Xcode 27.2에서 아래 점검 명령을 모두 통과하고 창이 열리는 것을 확인해 고정했어요.
- GPUI를 올릴 때는 별도 이슈에서 두 의존성의 `rev`를 같은 값으로 바꾸고 다시 점검해요.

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
