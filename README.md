# Papercast (페이퍼캐스트)

> 읽고 싶은 논문을 큐에 쌓아 두면, 내 Mac이 주기적으로 한 편씩
> **PDF 받기 → Claude 한국어 리뷰 → 팟캐스트 오디오 → 휴대폰 알림**까지 알아서 해 주는 개인용 도구.

이름은 Paper + Podcast. (다른 후보: `paper-radio`, `ronmun-cast`, `listen-paper`)
에이전트 지침은 [AGENTS.md](AGENTS.md) (`CLAUDE.md`는 이걸 불러와요).

## 한 줄 결론

- **Mac은 일꾼(Python)**: 리뷰(Claude)·대본(Codex)·오디오(NotebookLM 또는 TTS)는 Mac에서만, 구독 사용량만 써요.
- **클라우드는 AWS 서버리스**: 큐·추천·에피소드 저장과 API만. LLM은 안 불러요. **2시간마다 일꾼을 감시**하고 늦으면 ntfy로 휴대폰에 알려요.
- **PC는 Rust + GPUI 데스크톱 앱**(추천 카드 + 오른쪽 큐 사이드바, 끌어 놓기, PDF 끌어 올리기), **휴대폰은 Flutter iPhone 앱**. 웹은 나중.
- NotebookLM 팟캐스트 생성은 공식 API가 아직 없어 비공식 `notebooklm-py`로, 막히면 대본 + TTS로 넘어가요.

## 문서

### 제품 (`docs/product/`)
| 문서 | 내용 |
|---|---|
| [PRD](docs/product/prd.md) | 지금 하는 방식, 목표, 제약, 범위, 비목표, 성공 기준 |
| [로드맵·리스크·열린 질문](docs/product/roadmap.md) | 단계별 계획, 위험 요소, 아직 안 정한 것 |
| [결정 기록](docs/product/decisions.md) | 사용자가 정한 것 날짜순 |

### 설계 (`docs/architecture/`)
| 문서 | 내용 |
|---|---|
| [전체 구조](docs/architecture/overview.md) | 구성요소, 언어, 원칙 |
| [Mac 일꾼 파이프라인](docs/architecture/worker-pipeline.md) | 실행 방식 비교, 모듈, 상태 흐름, 스택 |
| [리뷰와 팟캐스트 생성](docs/architecture/review-and-podcast.md) | Claude 리뷰 프롬프트, NotebookLM 생성 옵션 |
| [백엔드](docs/architecture/backend.md) | AWS 서버리스, Google 로그인, 비용 |
| [API](docs/architecture/api.md) | 엔드포인트 초안 (사용자·일꾼·상태) |
| [데이터 모델](docs/architecture/data-model.md) | DynamoDB 항목, S3 키, 일꾼 SQLite |
| [PC 데스크톱 앱](docs/architecture/desktop-app.md) | GPUI 화면, 끌어 놓기, 성숙도·리스크·대안 |
| [iPhone 앱](docs/architecture/mobile-app.md) | Flutter, yometeku에서 가져올 것, 알림 |
| [프롬프트 저장·버전](docs/architecture/prompts.md) | 리뷰·대본 프롬프트를 백엔드에 버전으로, 앱에서 고치기·되돌리기 |
| [전달과 알림](docs/architecture/delivery.md) | 듣는 곳, ntfy 알림, 피드백 |

### 조사 (`docs/research/`)
| 문서 | 내용 |
|---|---|
| [NotebookLM 외부 호출](docs/research/notebooklm.md) | 공식 API·엔터프라이즈·비공식 라이브러리 비교, 쿼터 |
| [대본 + TTS](docs/research/audio-script-tts.md) | NotebookLM 없이 팟캐스트 만들기, 대본 프롬프트, TTS 비교 |
| [논문 탐색·추천](docs/research/paper-discovery.md) | 데이터 소스, 추천 전략 |

### 운영 (`docs/ops/`)
| 문서 | 내용 |
|---|---|
| [스케줄링](docs/ops/scheduling.md) | 우선순위, 실행 주기, 쿼터, 놓친 실행 |
| [워치독](docs/ops/watchdog.md) | 2시간 감시, "늦음"의 정의, 중복 방지, 푸시 |
| [배포와 저장소](docs/ops/deploy.md) | 저장소 구조, vibe-coding-playground, 구성요소별 배포 |

### 결정·개발
| 문서 | 내용 |
|---|---|
| [ADR 목록](docs/adr/README.md) | Python 일꾼, GPUI 데스크톱, Flutter iOS, AWS 서버리스, Google 로그인, 2시간 워치독, 프롬프트 백엔드 저장 |
| [개발 도구 추천](docs/dev/tooling.md) | 스킬·플러그인·MCP·하네스 비교, Top 5 |
