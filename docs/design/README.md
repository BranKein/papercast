# 화면 설계 (`docs/design/`)

2026-12-06 사용자 결정: **Figma는 쓰지 않아요.** 순서는 아래와 같아요([ADR 0013](../adr/0013-ui-design-docs-then-html-prototype.md)).

| 단계 | 무엇 | 누가 | 상태 |
|---|---|---|---|
| (a) 문서 | 정보 구조, 사용자 흐름, 화면 목록, 화면별 요소·상태 | 기획팀 | **이 폴더** (2026-12-06 초안) |
| (b) HTML 프로토타입 | 클릭되는 HTML 파일 하나(가짜 데이터), 이 문서의 화면·상태를 모두 볼 수 있게 | Codex (기획팀 브리프) | 다음 단계 ([roadmap](../product/roadmap.md)) |
| (c) GPUI | 프로토타입을 데스크톱 앱으로 옮기기 | 개발팀 | 4단계 |

| 문서 | 내용 |
|---|---|
| [ia.md](ia.md) | 정보 구조: 다루는 것들, **데스크톱 메인 한 화면의 구역 나누기와 이어짐**, 메뉴 막대 |
| [flows.md](flows.md) | 사용자 흐름: 첫 실행, 논문 넣기, 진행 보기, 듣기, 실패, 목표 올리기, 프롬프트, 엔진, 기기 |
| [screens.md](screens.md) | 화면 목록, 화면별 요소와 상태(빈·불러오는 중·진행 중·실패·오프라인), iPhone 화면 |

설계 기준이 되는 기능 문서: [desktop-app](../architecture/desktop-app.md), [runner](../architecture/runner.md), [engines](../architecture/engines.md), [prompts](../architecture/prompts.md), [worker-pipeline](../architecture/worker-pipeline.md) 3절(목표 단계·상태), [security](../architecture/security.md) 4절(기기·세션).

## 공통 규칙 (제안)

- 화면 글은 한국어, 존댓말 짧게("리뷰 만드는 중", "Claude 한도라 기다리는 중").
- 상태 색: 진행 중 파랑, 완료 초록, 기다림(쿼터·PDF 필요) 노랑, 실패 빨강, 꺼짐 회색. 색만으로 구분하지 않고 아이콘·글자를 같이.
- 단계 표시는 어디서나 같은 **단계 점** `● ● ○ ○`(PDF · 리뷰 · 대본 · 오디오). 목표 밖 단계는 점을 그리지 않아요.
- 키보드: `⌘K` 검색·명령, `⌘N` 논문 넣기, `Space` 재생/정지, `⌘,` 설정, `⌘1~4` 왼쪽 레일 이동.
- 시각은 "14:02 (3시간 전)"처럼 둘 다.
