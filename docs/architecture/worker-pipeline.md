# 실행 방식과 아키텍처

## 1. "어디서, 무엇이 돌릴까" 선택지

모든 안은 **내 Mac에서만** 돌고, Claude는 **구독 로그인 상태의 Claude Code**를 써서 API 과금이 없어요.
(주의: 셸에 `ANTHROPIC_API_KEY` 환경변수가 있으면 Claude Code가 API 키로 과금될 수 있으니 실행 환경에서 빼 둬야 함)

| 안 | 트리거 | 누가 일하나 | 장점 | 단점 |
|----|--------|------------|------|------|
| **A. Claude Desktop 예약 작업** | Code 탭 → Scheduled tasks, "Only on this computer" | Claude 세션 하나가 프롬프트대로 전 과정 수행 | 설정 제일 쉬움, 실행 기록이 앱에 세션으로 남음, 놓친 실행(최근 7일) 자동 보충 | **앱이 켜져 있어야** 함, 매 단계를 Claude가 하니 사용량 더 씀, 결과가 매번 조금씩 다를 수 있음 |
| **B. launchd + `claude -p`** | macOS launchd가 6시간마다 | Claude Code 헤드리스 한 번 | 앱 안 켜도 됨 | 전 과정을 Claude 한 번에 맡기면 A와 같은 단점 |
| **C. Python 파이프라인 + 필요한 곳만 Claude** ★ | launchd(기본) 또는 A의 예약 작업에서 `papercast tick` 실행 | 큐·다운로드·NotebookLM은 **Python 코드**, 리뷰 쓰기·논문 고르기만 `claude -p` | 결정적이고 재시도·로그가 쉬움, Claude 사용량은 리뷰에만, 트리거를 바꿔도 코드 그대로 | 코드를 좀 더 짜야 함 |
| D. n8n 같은 로컬 워크플로 도구 | 도구 내 크론 | 노드 조합 | 시각적 | 도구 하나 더 운영, 이 규모엔 과함 |

**추천: C안.** 
- 처음엔 **트리거를 Claude Desktop 예약 작업**으로 두고(설정 쉽고 실행 결과를 앱에서 보기 좋음),
  안정화되면 **launchd**로 옮겨 앱을 꺼 둬도 돌게 해요. 
- 예약 작업 프롬프트는 거의 `papercast tick 실행하고 결과 요약해 줘` 한 줄이 돼요.

공통 주의: Mac이 잠자면 실행이 건너뛰어져요. 
Claude Desktop의 **Keep computer awake** 또는 `pmset`으로 해당 시각 깨우기(`pmset repeat wakeorpoweron`)를 함께 써요. 노트북 덮개를 닫으면 잠드니 전원 연결 + 클램쉘 사용 시에만 확실해요.

> **플랫폼 버전([overview](overview.md))으로 가면** 큐·추천·에피소드의 원본은 클라우드로 옮기고, 이 문서의 Python 파이프라인은 **Mac 일꾼(worker)** 이 돼요. 아래 구조는 일꾼 내부 구조로 그대로 쓰고, `notebook` 모듈은 `AudioBackend`(NotebookLM / 대본+TTS, [audio-script-tts](../research/audio-script-tts.md))로 넓혀요.

## 2. 구성요소

```
                ┌──────────── papercast (Python CLI, ~/papercast) ────────────┐
 사용자 ──CLI─────▶ Queue (SQLite)  ◀── Discoverer (매일 1회) ◀── S2 / OpenAlex / arXiv
                │      │                         ▲                               │
                │      ▼ tick (6h)               │ claude -p (후보 랭킹)          │
                │  Fetcher ─▶ Reviewer ─▶ NotebookBackend ─▶ Publisher          │
                │  (PDF)     (claude -p)   (notebooklm-py)    (파일·RSS·알림)    │
                └──────────────────────────────────────────────────────────────┘
```

| 모듈 | 하는 일 |
|------|---------|
| `queue` | 논문 항목, 우선순위, 상태 관리 (SQLite 한 파일) |
| `resolver` | arXiv ID / DOI / URL / 제목 → 표준 메타데이터(S2·OpenAlex ID 포함) |
| `fetcher` | 오픈 액세스 PDF 찾아 받기, 못 찾으면 "PDF 필요"로 표시 |
| `reviewer` | `claude -p`로 리뷰 마크다운 생성 ([review-and-podcast](review-and-podcast.md)) |
| `notebook` | `NotebookBackend` 인터페이스. 구현체: `NotebookLMPyBackend`(지금), `GeminiNotebookApiBackend`(나중) |
| `publisher` | 결과 파일 정리, RSS 갱신, 알림 ([delivery](delivery.md)) |
| `discoverer` | 추천 후보 수집·점수·큐 투입 ([paper-discovery](../research/paper-discovery.md)) |
| `prompts` | 프롬프트 받기·캐시·템플릿 채우기. 클라우드에서 현재(또는 지정) 버전을 받고, 오프라인이면 `data/prompts/` 캐시, 그것도 없으면 기본 파일 ([prompts](prompts.md)) |
| `cloud` (3단계) | 클라우드 API 클라이언트: 작업 가져오기, 하트비트, 결과 올리기 ([api](api.md)) |

## 3. 논문 한 편의 상태 흐름

```
queued → fetching → fetched → reviewing → reviewed → uploading → generating → done
                ↘ needs_pdf            ↘ failed(stage, attempts, error)
```

- 각 단계는 **멱등**하게: 이미 PDF·리뷰가 있으면 건너뜀. 실패한 단계부터 다시 시작.
- NotebookLM 생성은 몇 분~십여 분 걸림 → `tick`은 생성 요청 후 최대 N분 기다리고, 안 끝나면 `generating` 상태로 두고 **다음 tick에서 회수**.
- **미리 리뷰해 두기(lookahead)**: NotebookLM 쿼터가 막혀도 Claude 리뷰는 다음 1~2편을 먼저 만들어 둘 수 있음.

## 4. 기술 스택 (최소한으로)

- Python 3.12 + `uv`, CLI는 표준 `argparse` 또는 `typer`
- SQLite (표준 `sqlite3`)
- HTTP: `httpx`
- NotebookLM: `notebooklm-py`
- 설정: `config.toml` (표준 `tomllib`)
- 알림: `ntfy` HTTP POST 또는 macOS `osascript` ([delivery](delivery.md))

## 5. 폴더 구조 (안)

```
~/papercast/
├── README.md, docs/              # 이 기획 문서들 (저장소 전체 구조는 ../ops/deploy.md)
├── config.toml                   # 주기, 편수, 키워드, 모델, 알림 설정
├── prompts/                      # 기본 프롬프트(처음 값·비상용). 원본은 백엔드 (prompts.md)
│   ├── review.md  rank.md  podcast.md
│   └── script-writer.md  script-editor.md   # 처음 내용은 POC팀 poc/prompts/
├── research/                     # 내가 지금 하는 연구 노트·초안 (추천의 기준)
├── inbox/                        # 직접 받은 PDF를 여기 넣으면 큐에 자동 추가/매칭
├── library/<paper-key>/
│   ├── meta.json  paper.pdf  review.md  episode.m4a
├── data/papercast.db, data/prompts/   # 받아 둔 프롬프트 캐시
├── logs/
└── src/papercast/
```

`<paper-key>` 예: `2026-arxiv-2611.01234-attention-sinks` (연도-출처-ID-짧은 제목)
