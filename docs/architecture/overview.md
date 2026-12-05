# 전체 구조

로컬 CLI만으로 끝내지 않고, **어디서든 큐를 관리하고 들을 수 있는 서비스**로 키우는 구조예요.
가장 중요한 원칙: **Claude·Codex·NotebookLM·TTS 같은 무거운 일은 내 Mac에서만** 하고, 클라우드는 저장·보여주기·감시만 해요. 클라우드에서는 LLM을 부르지 않아요.

## 1. 구성요소

```
 ┌── PC 데스크톱 앱 (Rust + GPUI) ──┐   ┌── iPhone 앱 (Flutter) ──┐   ┌ 웹 (나중, 낮은 우선순위) ┐
 │ 추천 카드 + 오른쪽 큐 사이드바     │   │ 듣기·큐 보기·알림        │   │ 읽기 전용 정도           │
 └───────────────┬──────────────────┘   └───────────┬────────────┘   └───────────┬────────────┘
                 │ HTTPS (Google ID 토큰)             │                            │
 ┌───────────────▼──────────────── AWS (서버리스) ─────▼────────────────────────────▼───┐
 │ API Gateway + Lambda(Python)   DynamoDB(큐·추천·에피소드·작업·하트비트)               │
 │ S3(PDF·오디오·대본·리뷰) + CloudFront                                                 │
 │ EventBridge Scheduler(2시간) → 워치독 Lambda → ntfy 푸시 (나중에 앱 푸시)              │
 └───────────────▲──────────────────────────────────────────────────────────────────────┘
                 │ 바깥으로 나가는 요청만 (작업 가져오기·하트비트·결과 올리기)
 ┌───────────────┴──────── 내 Mac: papercast worker (Python) ────────┐
 │ 추천 후보 계산 · PDF 받기 · 리뷰(Claude) · 대본(Codex)              │
 │ 오디오(NotebookLM 또는 TTS) · 결과 업로드                          │
 │ 트리거: Claude Desktop 예약 작업 / launchd                         │
 └────────────────────────────────────────────────────────────────────┘
```

| 구성요소 | 언어·기술 | 문서 | 결정 |
|---|---|---|---|
| Mac 일꾼 (worker) | Python 3.12 + uv | [worker-pipeline](worker-pipeline.md), [review-and-podcast](review-and-podcast.md) | [ADR 0001](../adr/0001-python-worker.md) |
| 백엔드 | AWS 서버리스, Lambda는 Python | [backend](backend.md), [api](api.md), [data-model](data-model.md) | [ADR 0004](../adr/0004-aws-serverless-backend.md), [ADR 0005](../adr/0005-google-login.md) |
| PC 데스크톱 앱 | Rust + GPUI | [desktop-app](desktop-app.md) | [ADR 0002](../adr/0002-rust-gpui-desktop.md) |
| iPhone 앱 | Flutter (iOS만) | [mobile-app](mobile-app.md) | [ADR 0003](../adr/0003-flutter-ios-app.md) |
| 워치독 | EventBridge Scheduler + Lambda + ntfy | [ops/watchdog](../ops/watchdog.md) | [ADR 0006](../adr/0006-two-hour-watchdog.md) |
| 프롬프트 저장 | DynamoDB 버전 기록 + 일꾼 캐시 | [prompts](prompts.md) | [ADR 0007](../adr/0007-prompts-in-backend.md) |
| 웹 | (낮은 우선순위) | 아래 3절 | — |

## 2. 원칙

- **Mac은 서버가 아니라 일꾼이에요.** 클라우드에 "다음 일 줘"라고 물어보고 결과를 올리기만 해서 Mac 쪽에 포트를 열 필요가 없어요.
- 큐와 추천 목록의 **원본은 클라우드(DynamoDB)** 에 있어요. 휴대폰·데스크톱에서 바꾼 순서를 Mac 일꾼이 다음 회차에 그대로 따라요.
- 일꾼의 로컬 SQLite는 작업용 캐시(HTTP 캐시, 진행 상태)로만 남겨요.
- Mac이 꺼지거나 잠들면 아무 일도 안 일어나니, **클라우드가 2시간마다 일꾼이 살아 있고 예정된 일이 됐는지 확인**하고 아니면 휴대폰에 알려요([watchdog](../ops/watchdog.md)).
- 연구 노트(`research/`)는 **클라우드에 올리지 않고** Mac에만 둬요. 클라우드에는 거기서 나온 검색 키워드만 올라가요.

## 3. 웹은 낮은 우선순위

2026-12-05 결정으로 PC 화면은 웹 대신 **데스크톱 앱(GPUI)** 이 맡아요. 웹은 꼭 필요해지면(다른 PC에서 큐 보기 등) 읽기 위주로 나중에 만들어요.
처음 기획한 웹 화면 배치(추천 카드 + 오른쪽 큐 사이드바)는 [desktop-app](desktop-app.md)으로 옮겼어요.
