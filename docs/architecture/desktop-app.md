# PC 데스크톱 앱 (Rust + GPUI)

2026-12-05 결정: PC에서 쓰는 화면은 웹 페이지가 아니라 **Rust + GPUI(Zed 에디터의 GUI 프레임워크) 데스크톱 앱**이에요. 결정 기록은 [ADR 0002](../adr/0002-rust-gpui-desktop.md).
앱은 [일꾼 CLI](cli.md)로 로컬 데이터를 조회하고 수정해요. 클라우드 연동은 [API 설계](api.md)를 따르게 돼요.

## 1. 맡는 일

- **화면**: 추천·큐·진행 상태·라이브러리(리뷰·대본·에피소드)·프롬프트·설정을 한 창에서. 정보 구조·흐름·화면별 요소는 **[docs/design](../design/README.md)** 에 있어요(2026-12-06부터 화면 설계의 원본).
- **설정**: 항목 목록에서 한 항목을 고르면 해당 상세 화면을 열어요. 상세의 **← 설정**으로 목록에 돌아갈 수 있고, 설정 탭을 벗어났다가 다시 열면 목록부터 보여요.
- **실행 주체**: 메뉴 막대에 상주하는 백그라운드 서비스가 스케줄을 돌리고 Python 일꾼을 자식 프로세스로 실행해요. Claude·Codex 연결 버튼(설치 감지·로그인 확인·연결 테스트)도 여기. 자세히는 [runner](runner.md).
- **로그인·기기**: Google 로그인 → 자체 토큰, 이 Mac을 일꾼 기기로 등록, 기기·세션 관리([security](security.md) 4절).
- **"진행 중" 표시**: 일꾼의 `in_progress`는 일부만 끝났다는 뜻이라([cli](cli.md)), 앱은 실제 실행이 그 항목에 있을 때만 "진행 중"으로 보여 주고 아니면 대기로 다뤄요. 시각은 모두 이 Mac의 시간대로 보여 줘요.
- **만든 정보**: 라이브러리 단계 줄에는 대표 모델과 폴백 여부를 표시해요. 에피소드 상세에서는 리뷰와 대본 부품별로 실제 모델을 확인할 수 있어요.

처음 그린 배치(추천 카드 + 오른쪽 큐 사이드바, 카드를 큐로 끌기, Finder PDF 끌어 놓기)는 그대로 살리고, 진행 상태·목표 단계·미니 플레이어를 더했어요([design/ia](../design/ia.md)).

### 저장 폴더

기본 위치는 `~/Library/Application Support/Papercast`예요. PDF·리뷰·대본·오디오는 이 폴더의 `library/<id>/`에 논문마다 따로 저장해요.
설정에서 현재 폴더를 Finder로 열거나 위치를 바꿀 수 있어요. 선택한 절대 경로는 `~/Library/Application Support/PapercastApp/app.json`의 `data_home`에 저장해요.
기본 위치로 되돌리면 `data_home`을 지우고, `PAPERCAST_HOME`이 설정되어 있으면 그 경로를 사용해요. 위치를 바꿔도 기존 파일은 옮기지 않아요.

## 2. 기술 구성 (제안)

| 부분 | 선택 |
|---|---|
| UI | `gpui` + 위젯은 [gpui-component](https://github.com/longbridge/gpui-component)(버튼·목록·입력·테마 60여 개, Longbridge Pro가 실제로 씀) |
| HTTP | `reqwest` + `serde`, 비동기는 GPUI의 executor(`cx.spawn`) 위에서 |
| 로그인 | 시스템 브라우저 + `127.0.0.1` 루프백 OAuth(PKCE), 토큰은 `keyring` 크레이트로 macOS 키체인 |
| PDF 올리기 | `POST /uploads/pdf`로 서명 URL 받기 → S3에 PUT → 큐에 추가 |
| 오디오 재생 | `rodio`로 재생하고 `papercast-cli progress`로 로컬 재생 기록 저장 |
| 프롬프트 편집 | gpui-component의 여러 줄 입력/코드 편집기, 버전 비교는 `similar` 크레이트로 줄 단위 차이 |
| 상태 | 화면 상태는 GPUI `Entity`, 서버 데이터는 메모리 캐시 + 새로고침 버튼/주기 폴링 (실시간 푸시 없음). 이 Mac의 진행 상태는 일꾼 JSON 이벤트로 바로 |
| 메뉴 막대·로그인 항목 | `NSStatusItem`(`tray-icon` 또는 `objc2`), `SMAppService` — [runner](runner.md) 2절 |
| 일꾼 실행 | `std::process::Command`(프로세스 그룹), 표준 출력 JSON 줄 읽기 |

주 엔진은 Claude와 Codex 중에서 골라요. 새 주 엔진이 기존 폴백과 같으면 폴백을 다른 엔진으로 자동 전환해요. 폴백에서는 주 엔진과 다른 엔진이나 ‘없음’을 고를 수 있고, 이미 ‘없음’이면 주 엔진을 바꿔도 그대로 유지해요.

설정 > 엔진에서 리뷰와 대본의 주 엔진·폴백 엔진·모델·폴백 모델을 각각 골라요. 대본 카드는 쓰기 설정을 표시하고, 변경한 값을 쓰기·늘리기·다듬기 세 단계에 함께 저장해요. 기존에 따로 저장한 값이 있으면 대본 카드에 안내해요. 모델 드롭다운에서 고르면 바로 저장해요. 첫 항목은 CLI 기본이고, CLI가 보고한 이름이나 카탈로그 추정값을 표시해요. 목록에 없는 저장값도 표시하며, 직접 입력을 고르면 이름을 적어 저장할 수 있어요.

엔진 사용량은 시작 시와 이후 5분마다 별도 백그라운드 CLI로 조회하며, 일반 상태 갱신이나 조회 실패 사이에는 마지막 조회 값을 유지해요.

큐 사이드바와 상단의 ‘지금 하는 일’은 같은 항목 상태를 보여 줘요. 목표를 바꾸거나 단계 이벤트를 받거나 실행이 끝나면 일꾼의 항목 상태를 다시 읽어요. 목표 단계 또는 그 이후 단계가 진행 중이면 ‘마지막 단계’로 표시하고, 진행 중인 단계가 끝나서 현재 목표를 충족하면 큐의 ‘방금 끝남’으로 옮겨요.

### 재생 기록

재생 중에는 [`papercast-cli progress`](cli.md#progress)를 10초 간격 이상으로 백그라운드에서 호출해요. 일시 정지·에피소드 전환·창 닫기·앱 종료·재생 완료 시에는 즉시 저장을 요청해요. 같은 항목에 대기 중인 요청이 여러 개면 최신 위치를 보내고, 호출은 순서대로 처리해요. 길이를 아는 오디오의 끝까지 10초 이하로 남았거나 재생이 끝나면 `finished`를 기록해요.

이어 듣기와 라이브러리 표시는 일꾼이 돌려준 항목의 `listening`을 사용해요. 처음 이전할 때는 `listening`이 비어 있는 항목에 한해 기존 `playback.json`의 위치를 사용하고, CLI 저장이 성공하면 이전 위치를 정리해요. 배속은 계속 `playback.json`에 저장해요. 앱 종료 시에는 GPUI의 종료 대기 시간 안에서 저장을 시도해요.

### 끌어 놓기 (GPUI에서 되는 것)

- **앱 안 끌기(카드 → 큐, 큐 순서 바꾸기)**: `on_drag(값, 미리보기)` + `drag_over::<T>` + `on_drop::<T>`로 돼요. Zed의 탭·파일 트리가 이 방식이에요.
- **Finder에서 파일 끌어 오기**: `ExternalPaths` 타입으로 받아요. Zed의 에이전트 패널이 `.drag_over::<ExternalPaths>(…)` + `.on_drop(cx.listener(|this, paths: &ExternalPaths, …| …))`로 파일 끌어 놓기를 받고 있어요. macOS에서 끌기 상태가 안 풀리던 버그가 최근 고쳐졌어요(zed#48727).
- 그래서 필요한 기능은 **API로는 다 있어요.** 다만 문서가 거의 없어서 Zed 소스를 예제로 읽어야 해요.

## 3. GPUI 성숙도와 리스크 (2026-12 조사)

| 항목 | 상황 |
|---|---|
| 버전 | 1.0 전. 버전 사이에 API가 자주 깨짐 |
| 배포 | crates.io의 공식 `gpui` 0.2.2는 2025-10 이후 멈춰 있고, Zed가 GPUI를 별도 저장소로 떼어 내는 중. 보통은 Zed 저장소를 **git 의존성 + 커밋 고정**으로 씀. 커뮤니티 포크(`gpui-standalone`, `xgpui`, `gpui-box` 등)도 여럿 |
| 문서 | 공식 문서 적음. Zed 소스·`gpui-component` 예제가 사실상 문서 |
| 플랫폼 | macOS가 제일 잘 됨(Zed 주력). 우리도 Mac만 쓰니 맞음 |
| 실사용 | Zed, Longbridge Pro 등 |

**리스크와 대응**
- 업데이트로 깨짐 → GPUI·gpui-component를 **한 커밋에 고정**하고, 올릴 때만 따로 이슈로 처리. 포크 여러 개를 섞지 않기(같은 이름의 타입이라도 다른 크레이트면 서로 안 맞음).
- AI 에이전트가 GPUI 코드를 잘 못 씀(학습 자료 적음) → 브리프에 Zed·gpui-component의 참고 파일 경로를 꼭 넣기, 화면 하나씩 작게 나누기.
- 초기 1~2일 **스파이크**로 확인: 창 + 카드 목록 + 사이드바, 카드 → 큐 끌기, Finder PDF 끌어 놓기, 키체인 저장, 메뉴 막대 아이콘 + 창 닫아도 살아 있기. 셋 중 하나라도 막히면 아래 대안으로.

### 대안 (막히면)

| 대안 | 장점 | 단점 |
|---|---|---|
| **egui (eframe)** | 순수 Rust, 문서·예제 많음, 1.0 전이지만 안정적. 파일 끌어 놓기(`dropped_files`) 기본 지원 | 즉시 모드라 카드 그리드·부드러운 끌기 애니메이션은 손이 더 감, 겉모습이 덜 네이티브 |
| **Tauri 2** | 화면은 웹(React + dnd-kit, 처음 웹 기획 그대로), 백엔드는 Rust. 파일 끌어 놓기 이벤트 기본 지원, 문서 풍부 | 웹뷰라 "웹 대신 네이티브"라는 결정 취지와 어긋남 |

추천 순서: GPUI 스파이크 → 막히면 **Tauri 2**(화면 설계를 그대로 쓸 수 있음) → Rust만 고집하면 egui.

참고: [gpui-component](https://github.com/longbridge/gpui-component), [GPUI 분리 소식](https://alphasignal.ai/news/zed-breaks-gpui-out-of-its-editor-monorepo-into-a-standalone-rust-package), [Zed 외부 파일 끌어 놓기 커밋](https://git.secluded.site/zed/commit/275c808b039cf83a60fae40438de5538778af830), [macOS 끌기 버그 수정](https://git.secluded.site/zed/commit/87c92f3db314061f79d6945a9bd8d22227915d4f)
