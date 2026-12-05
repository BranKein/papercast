# Papercast (페이퍼캐스트)

> 읽고 싶은 논문을 큐에 쌓아 두면, 내 컴퓨터가 6시간마다 한 편씩
> **PDF 받기 → Claude 한국어 리뷰 → NotebookLM 팟캐스트 → 알림**까지 알아서 해 주는 개인용 도구.

이름은 Paper + Podcast. 짧고, 폴더명과 CLI 이름(`papercast`)으로 쓰기 편해서 골랐어요.
(다른 후보: `paper-radio`, `ronmun-cast`, `listen-paper`)

## 문서 목록

| # | 문서 | 내용 |
|---|------|------|
| 01 | [개요와 요구사항](docs/01-overview.md) | 지금 하는 방식, 목표, 범위, 비목표 |
| 02 | [NotebookLM 외부 호출 조사](docs/02-notebooklm-research.md) | 공식 API·엔터프라이즈·비공식 라이브러리 비교, 쿼터 |
| 03 | [실행 방식과 아키텍처](docs/03-architecture.md) | 스케줄러 선택지 비교, 구성요소, 데이터 흐름, 폴더 구조 |
| 04 | [논문 탐색·추천](docs/04-paper-discovery.md) | 키워드·인용 그래프·연구 주제·신규 논문 추적 전략 |
| 05 | [큐와 스케줄링](docs/05-queue-and-scheduling.md) | 큐 모델, 우선순위, 실행 주기, 쿼터 관리 |
| 06 | [리뷰 생성과 팟캐스트 만들기](docs/06-review-and-podcast.md) | Claude 리뷰 프롬프트, NotebookLM 생성 옵션 |
| 07 | [전달과 알림](docs/07-delivery.md) | 알림 방법, 휴대폰에서 듣는 법(개인 RSS 등) |
| 08 | [로드맵·리스크·결정할 것](docs/08-roadmap-and-risks.md) | 단계별 계획, 위험 요소, 열린 질문 |
| 09 | [NotebookLM 없이 팟캐스트 만들기](docs/09-audio-without-notebooklm.md) | Codex 대본 + 로컬/클라우드 TTS, 대본 프롬프트 설계 |
| 10 | [플랫폼: 웹·클라우드 백엔드·앱](docs/10-platform.md) | 추천+큐 사이드바 웹, AWS 서버리스, Google 로그인, 휴대폰 앱, vibe-coding-playground로 옮기기 |

## 한 줄 결론

- **NotebookLM(현재 이름 Gemini Notebook)은 개인 계정용 공식 API가 2026년 11월부터 미리보기로 열렸지만, 아직 노트북·소스만 다루고 팟캐스트(오디오 오버뷰) 생성은 못 해요.**
- 팟캐스트 자동 생성은 지금은 **비공식 라이브러리 `notebooklm-py`** 로만 가능해요(구글 내부 API를 쓰니 깨질 수 있음).
  공식 API에 "Generating artifacts"가 로드맵에 있으니, 나오면 갈아탈 수 있게 어댑터로 감싸 둬요.
- 실행은 **Claude Desktop의 로컬 예약 작업(Scheduled tasks)** 으로 → Claude 구독 사용량만 쓰고 API 비용 없음.
- 오디오는 두 가지 방식: **NotebookLM** 또는 **대본(Codex) + TTS(로컬 Qwen3-TTS 등 / 클라우드 Gemini TTS)**. 에피소드마다 고를 수 있고, 하나가 막히면 다른 쪽으로 넘어가요. (09)
- 플랫폼으로 키울 때: **Mac은 일꾼**, 큐·추천·에피소드는 **AWS 서버리스**(vibe-infra 재사용), 웹 `papercast.yeonhyuk.me` + Google 로그인, 듣기는 개인 RSS → 필요하면 Expo 앱. 클라우드에서는 LLM을 부르지 않아요. (10)
