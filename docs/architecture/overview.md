# 전체 구조

지금은 사용자 1명(나)이 쓰지만, **다른 사람에게 나눠 줘도 되는 구조**로 잡아 둬요(2026-12-06 요청). 이 문서 하나로 구성요소·경계·데이터 흐름·신뢰 경계를 봐요. 보안 자세히는 [security](security.md).

가장 중요한 원칙 두 가지:
- **무거운 일(Claude·Codex·NotebookLM·TTS)은 각 사용자의 Mac에서, 그 사용자의 구독으로만** 해요. 클라우드는 저장·조회·감시만 하고 **LLM을 부르지 않아요.**
- **클라우드는 여러 사용자가 같이 쓰지만 데이터는 사용자별로 완전히 나뉘어요.** 모든 데이터는 토큰에서 나온 `user_id` 아래에만 있어요.

## 1. 구성요소 다이어그램

```
┌──────────────────────── 사용자 A의 Mac (신뢰 경계 ①: 사용자 기기) ────────────────────────┐
│                                                                                           │
│  ┌─ Papercast 데스크톱 앱 (Rust + GPUI) ───────────────────┐                               │
│  │ 창: 추천·큐·진행·라이브러리·프롬프트·설정               │   키체인: 세션 토큰,           │
│  │ 메뉴 막대 + 백그라운드 서비스: 6시간 스케줄, 일꾼 감독  │ ◀─ 기기 비밀, 클라우드 TTS 키  │
│  │ 연결: Claude·Codex 감지/로그인 확인/연결 테스트          │                               │
│  └───────┬──────────────────────────────────────────────────┘                               │
│          │ 자식 프로세스로 실행 (JSON 진행 이벤트)                                           │
│  ┌───────▼─ papercast worker (Python) ─────────────────────┐   ┌ 신뢰 경계 ②: LLM 실행 ──┐  │
│  │ fetch → review → script → audio → upload                │──▶│ claude -p / codex exec   │  │
│  │ 작업 폴더 jobs/<id>/ 만 LLM에게 보여 줌                 │   │ 작업 폴더만, 읽기 전용,  │  │
│  │ NotebookLM(notebooklm-py) · TTS(Qwen3 등)                │   │ 네트워크 도구 없음       │  │
│  └───────┬─────────────────────────────────────────────────┘   └──────────────────────────┘  │
│          │ research/ (연구 노트) 는 Mac 밖으로 안 나감                                       │
└──────────┼───────────────────────────────────────────────────────────────────────────────────┘
           │ HTTPS, 바깥으로 나가는 요청만 (신뢰 경계 ③: 인터넷)
           │  사용자 토큰(앱) / 기기 토큰(일꾼) · S3는 짧은 서명 URL
┌──────────▼──────────────────────── AWS (서버리스, 여러 사용자 공용) ─────────────────────────┐
│ API Gateway ─ Lambda authorizer(자체 JWT 검증) ─ Lambda(Python) API                         │
│ DynamoDB: 모든 항목 PK = USER#<id> (신뢰 경계 ④: 사용자 사이)                               │
│ S3: u/<user_id>/… 아래에만, 공개 차단, 서명 URL로만 · KMS(토큰 서명 키)                      │
│ EventBridge Scheduler(2시간) → 워치독 Lambda → 사용자별 ntfy (나중에 앱 푸시)                │
└──────────▲──────────────────────────▲─────────────────────────────▲──────────────────────────┘
           │ 사용자 토큰               │ RSS 토큰 주소 (⑤: 공유 링크) │ Google ID 토큰은 로그인 때 한 번
┌──────────┴──────────┐   ┌───────────┴───────────┐        ┌────────┴─────────┐
│ iPhone 앱 (Flutter) │   │ 팟캐스트 앱 (RSS 구독) │        │ Google 로그인     │
└─────────────────────┘   └───────────────────────┘        └──────────────────┘

밖의 서비스 (사용자 Mac에서 직접): Claude·Codex 구독, NotebookLM(사용자 Google 계정), arXiv·S2·OpenAlex, 클라우드 TTS(선택)
```

## 2. 구성요소별 경계

| 구성요소 | 맡는 일 | 하지 않는 일 | 가진 비밀 | 이야기하는 상대 | 문서 |
|---|---|---|---|---|---|
| **데스크톱 앱** (Rust + GPUI) | 화면 전부, 로그인, 기기 등록, **스케줄·실행 주체**(메뉴 막대 상주), Claude·Codex 연결 확인, 일꾼 실행·감독, PDF 끌어 올리기 | LLM 프롬프트 내용 만들기, 파이프라인 단계 로직 | 세션 토큰(키체인), 기기 비밀(키체인) | 백엔드 API, 일꾼(자식 프로세스), 로컬 CLI(연결 확인만) | [desktop-app](desktop-app.md), [runner](runner.md), [design](../design/README.md) |
| **일꾼** (Python) | 작업 가져오기, PDF·텍스트, 리뷰·대본·랭킹(LLM 호출), 오디오, 결과 올리기, 하트비트 | 화면, 스케줄 결정(앱이나 대안 트리거가 부름), 다른 사용자 데이터 | 기기 토큰(키체인에서 읽음), NotebookLM 쿠키, 클라우드 TTS 키 | 백엔드 일꾼 API, S3 서명 URL, 로컬 CLI, NotebookLM, 논문 API | [worker-pipeline](worker-pipeline.md), [engines](engines.md) |
| **로컬 LLM CLI** (`claude`, `codex`) | 리뷰·대본·랭킹 글 쓰기 | 파일 쓰기, 네트워크 도구, 작업 폴더 밖 읽기 | 없음(구독 로그인은 CLI 자체가 관리) | 각 회사 서버 | [security](security.md) 3절 |
| **백엔드** (AWS 서버리스) | 사용자·기기·토큰, 큐·추천·에피소드·프롬프트·설정 저장, 서명 URL 발급, 워치독, RSS | **LLM 호출**, 오디오 만들기 | 토큰 서명 키(KMS), ntfy 토픽 | 앱, 일꾼, Google 공개키, ntfy | [backend](backend.md), [api](api.md), [data-model](data-model.md) |
| **iPhone 앱** (Flutter) | 듣기, 대본 보기, 큐 간단 조작(목표 단계 포함), 상태 | 실행, 프롬프트 편집 | 세션 토큰(보안 저장소) | 백엔드 API | [mobile-app](mobile-app.md) |
| **워치독** (Lambda) | 사용자마다 일꾼 하트비트·작업 진행 확인 후 알림 | 일꾼 깨우기·고치기 | ntfy 토픽 | DynamoDB, ntfy | [watchdog](../ops/watchdog.md) |

## 3. 데이터 흐름

### 3.1 논문 하나가 듣는 데까지

```
앱/iPhone ── POST /queue {논문, target: review|script|audio} ──▶ 백엔드: Item + 단계별 Job 만들기
                                                                     │
데스크톱 앱 서비스 ── 6시간 tick (또는 사용자의 수동 실행) ───────────┤
   └▶ 일꾼: claim → 이미 된 단계는 건너뛰고 fetch → review → script → audio(목표까지)
            단계마다 엔진 남은 사용량 확인(기준 아래면 폴백 또는 멈춤) → 서명 URL로 업로드 → 완료 보고
                                                                     │
iPhone·데스크톱·RSS ◀── 서명 URL로 듣기, 진행·평점 저장 ◀────────────┘
```
- 목표 단계가 `review`인 논문은 리뷰에서 끝나요. 실행 시점과 상태 흐름은 [worker-pipeline](worker-pipeline.md) 3절, [scheduling](../ops/scheduling.md).
- 엔진(Claude·Codex)과 모델은 단계마다 설정에서 골라요([engines](engines.md)).

### 3.2 로그인과 기기 등록

```
데스크톱 앱 ─ 브라우저 Google 로그인(PKCE) ─▶ Google ID 토큰
            ─ POST /auth/google ─▶ 백엔드: ID 토큰 검증, 가입 허용 확인 → 자체 access(15분) + refresh(30일, 회전)
            ─ POST /devices ─▶ 이 Mac을 일꾼 기기로 등록 → device_secret (한 번만 보여 줌) → 키체인
일꾼       ─ POST /auth/device (device_secret) ─▶ 일꾼 전용 access(15분, /worker/* 만)
```
자세히는 [security](security.md) 4절.

### 3.3 결과 올리기

일꾼이 `kind`·`sha256`·크기를 알리고 → 백엔드가 **그 사용자·그 작업 경로로 고정된** 짧은 서명 URL 발급 → S3에 올림 → 완료 보고 → 백엔드가 해시·크기 확인 후 반영. [security](security.md) 4.3.

## 4. 여러 사용자

| 주제 | 설계 |
|---|---|
| 데이터 분리 | 모든 사용자 데이터는 DynamoDB `PK = USER#<id>`, S3 `u/<user_id>/` 아래. `user_id`는 **토큰에서만** 꺼내요(요청 본문·경로 값은 안 믿음). 논문 메타데이터(제목·저자 같은 공개 정보)만 `PAPER#<key>`로 공유 |
| 일꾼 | 사용자마다 **자기 Mac에서 자기 일꾼**, 자기 Claude·Codex·NotebookLM 계정. 한 사용자가 Mac을 여러 대 등록할 수 있지만 작업 하나는 한 기기만 가져가요(조건부 쓰기) |
| 프롬프트 | 사용자마다 따로. 가입 때 저장소 기본값으로 1번 버전을 만들어 줘요. 남의 프롬프트를 쓰지 않아요 |
| 가입·등급 | **누구나 Google로 가입**(2026-12-06 확정). 회원 등급 Free / Plus / Pro(Free 하루 1편)를 운영자가 이메일 기준으로 수동 부여, 결제는 나중. 운영자 회원 관리는 관리자 API + CLI. [membership](../product/membership.md), [ADR 0014](../adr/0014-open-signup-and-tiers.md) |
| 비용 | **AI 사용량(Claude·Codex·NotebookLM)은 각 사용자 본인의 구독**이라 운영자 부담이 없어요. 운영자 비용은 S3 저장·CloudFront 전송·API(Lambda·API Gateway·DynamoDB)뿐 → 사용자별 저장 한도·보관 기간·요청 한도([backend](backend.md) 5절) |
| 운영자 접근 | 리뷰·대본·오디오는 서버에서 암호화돼 저장되지만 운영자는 볼 수 있어요. 남에게 나눠 줄 때 이걸 알려야 해요(종단 암호화는 비목표, [security](security.md) 7절) |
| 배포 | 남에게 줄 Mac 앱은 Developer ID 서명·공증이 필요(유료 Apple Developer 계정). 일꾼은 앱에 같이 들어가요([runner](runner.md)) |

결정 기록: [ADR 0008](../adr/0008-multi-user-and-own-tokens.md).

## 5. 신뢰 경계 요약

| 번호 | 경계 | 무엇을 막나 | 자세히 |
|---|---|---|---|
| ① | 사용자 Mac 안 (앱·일꾼·키체인) | 비밀 값 유출, 다른 앱이 토큰 읽기 | [security](security.md) 3.4 |
| ② | 일꾼 ↔ LLM CLI | 논문·프롬프트 속 주입 문구가 파일·비밀·네트워크에 닿기 | [security](security.md) 3.1~3.3 |
| ③ | Mac·휴대폰 ↔ 클라우드 | 도청, 토큰 도난, 위조 업로드 | [security](security.md) 4 |
| ④ | 클라우드 안 사용자 사이 | 남의 데이터 읽기·쓰기 | [security](security.md) 4.5 |
| ⑤ | 공유 링크 (RSS) | 주소 유출 시 계속 들음 | [security](security.md) 4.6 |

## 6. 원칙

- **Mac은 서버가 아니라 일꾼이에요.** 클라우드에 "다음 일 줘"라고 물어보고 결과를 올리기만 해서 Mac 쪽에 포트를 열 필요가 없어요.
- 큐·추천·에피소드·프롬프트·설정의 **원본은 클라우드**예요. 일꾼의 로컬 SQLite는 작업용 캐시(HTTP 캐시, 진행 상태)로만 써요.
- Mac이 꺼지거나 잠들면 아무 일도 안 일어나니, **클라우드가 2시간마다 확인**하고 늦으면 그 사용자 휴대폰에 알려요([watchdog](../ops/watchdog.md)).
- 연구 노트(`research/`)는 **클라우드에 올리지 않아요.** 클라우드에는 거기서 나온 검색 키워드만 올라가요.
- 실행 주체는 **데스크톱 앱**이에요. Claude Desktop 예약 작업·launchd는 대안이에요([runner](runner.md), [ADR 0009](../adr/0009-desktop-app-runs-worker.md)).

## 7. 기술 표

| 구성요소 | 언어·기술 | 결정 |
|---|---|---|
| 일꾼 | Python 3.12 + uv | [ADR 0001](../adr/0001-python-worker.md) |
| 백엔드 | AWS 서버리스, Lambda는 Python | [ADR 0004](../adr/0004-aws-serverless-backend.md), [ADR 0008](../adr/0008-multi-user-and-own-tokens.md) |
| 데스크톱 앱 | Rust + GPUI, 실행 주체 | [ADR 0002](../adr/0002-rust-gpui-desktop.md), [ADR 0009](../adr/0009-desktop-app-runs-worker.md) |
| iPhone 앱 | Flutter (iOS만) | [ADR 0003](../adr/0003-flutter-ios-app.md) |
| 워치독 | EventBridge Scheduler + Lambda + ntfy | [ADR 0006](../adr/0006-two-hour-watchdog.md) |
| 프롬프트 | 사용자별 DynamoDB 버전 기록 + 일꾼 캐시 | [ADR 0007](../adr/0007-prompts-in-backend.md) |
| 엔진 선택 | 단계별 Claude/Codex + 모델 | [ADR 0010](../adr/0010-per-stage-engines.md) |
| 목표 단계 | 논문마다 리뷰/대본/오디오, 6시간 tick에서 이어서 | [ADR 0011](../adr/0011-per-paper-target-stage.md) |
| 웹 | 낮은 우선순위. 필요해지면 읽기 위주로 나중에 | [ADR 0002](../adr/0002-rust-gpui-desktop.md) |
