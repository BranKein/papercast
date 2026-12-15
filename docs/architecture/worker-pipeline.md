# 실행 방식과 아키텍처

## 1. "어디서, 무엇이 돌릴까" 선택지

모든 안은 **내 Mac에서만** 돌고, Claude는 **구독 로그인 상태의 Claude Code**를 써서 API 과금이 없어요.
(주의: 셸에 `ANTHROPIC_API_KEY` 환경변수가 있으면 Claude Code가 API 키로 과금될 수 있으니 실행 환경에서 빼 둬야 함)

| 안 | 트리거 | 누가 일하나 | 장점 | 단점 |
|----|--------|------------|------|------|
| **A. Claude Desktop 예약 작업** | Code 탭 → Scheduled tasks, "Only on this computer" | Claude 세션 하나가 프롬프트대로 전 과정 수행 | 설정 제일 쉬움, 실행 기록이 앱에 세션으로 남음, 놓친 실행(최근 7일) 자동 보충 | **앱이 켜져 있어야** 함, 매 단계를 Claude가 하니 사용량 더 씀, 결과가 매번 조금씩 다를 수 있음 |
| **B. launchd + `claude -p`** | macOS launchd가 6시간마다 | Claude Code 헤드리스 한 번 | 앱 안 켜도 됨 | 전 과정을 Claude 한 번에 맡기면 A와 같은 단점 |
| **C. Python 파이프라인 + 필요한 곳만 Claude** ★ | launchd(기본) 또는 A의 예약 작업에서 `papercast-cli tick` 실행 | 큐·다운로드·로컬 음성 합성은 Python 코드, 리뷰·논문 고르기·대본에는 언어 모델 사용 | 재시도·로그가 쉬움, 트리거를 바꿔도 코드 그대로 | 코드를 좀 더 짜야 함 |
| D. n8n 같은 로컬 워크플로 도구 | 도구 내 크론 | 노드 조합 | 시각적 | 도구 하나 더 운영, 이 규모엔 과함 |
| **E. 데스크톱 앱 서비스 + C안 코드** ★★ | Papercast 앱의 백그라운드 서비스(메뉴 막대 상주) | C안과 같음, 앱이 일꾼을 자식 프로세스로 | 연결 버튼·진행 상태를 앱에서 바로, 창을 닫아도 돎 | 앱(4단계)이 있어야 함 |

**추천: C안 코드 + E안 트리거.** 2026-12-06 사용자 확정: **Rust는 GUI(데스크톱 앱)에만, 파이프라인·일꾼은 Python.** 2026-12-06부터 **실행 주체는 데스크톱 앱**이에요([runner](runner.md), [ADR 0009](../adr/0009-desktop-app-runs-worker.md)). 앱이 생기기 전(1~3단계)에는:
- 처음엔 **트리거를 Claude Desktop 예약 작업**으로 두고(설정 쉽고 실행 결과를 앱에서 보기 좋음),
  안정화되면 **launchd**로 옮겨 앱을 꺼 둬도 돌게 해요. 
- 예약 작업 프롬프트는 거의 `papercast-cli tick 실행하고 결과 요약해 줘` 한 줄이 돼요.

공통 주의: Mac이 잠자면 실행이 건너뛰어져요. 
Claude Desktop의 **Keep computer awake** 또는 `pmset`으로 해당 시각 깨우기(`pmset repeat wakeorpoweron`)를 함께 써요. 노트북 덮개를 닫으면 잠드니 전원 연결 + 클램쉘 사용 시에만 확실해요.

> **플랫폼 버전([overview](overview.md))으로 가면** 큐·추천·에피소드의 원본은 클라우드로 옮기고, 음성 합성은 Mac 일꾼에서 해요.

## 2. 구성요소

```
                ┌──────────── papercast (Python CLI, ~/papercast) ────────────┐
 사용자 ──CLI─────▶ Queue (SQLite)  ◀── Discoverer (매일 1회) ◀── S2 / OpenAlex / arXiv
                │      │                         ▲                               │
                │      ▼ tick (6h)               │ claude -p (후보 랭킹)          │
                │  Fetcher ─▶ Reviewer ─▶ Script ─▶ Audio ─▶ Publisher          │
                │  (PDF)     (리뷰)       (대본)   (로컬 TTS) (파일·RSS·알림)   │
                └──────────────────────────────────────────────────────────────┘
```

| 모듈 | 하는 일 |
|------|---------|
| `queue` | 논문 항목, 우선순위, 상태 관리 (SQLite 한 파일) |
| `resolver` | arXiv ID / DOI / URL / 제목 → 표준 메타데이터(S2·OpenAlex ID 포함) |
| `fetcher` | 오픈 액세스 PDF 찾아 받기, 못 찾으면 "PDF 필요"로 표시 |
| `reviewer` | 리뷰 마크다운 생성, 엔진은 설정대로 ([review-and-podcast](review-and-podcast.md)) |
| `engines` | Claude·Codex 어댑터: 작업 폴더·권한 플래그·환경 비우기·시간 제한·결과 받기 ([engines](engines.md), [security](security.md) 3.1) |
| `usage` | 엔진 사용률 읽기, 폴백 판단 ([engines](engines.md) 4~5절) |
| `stages.script` | 한국어 팟캐스트 대본을 생성하고 검사해요 |
| `stages.audio` | 대본을 로컬에서 음성으로 합성하고 `episode.m4a`와 `timings.json`을 써요 |
| `publisher` | 결과 파일 정리, RSS 갱신, 알림 ([delivery](delivery.md)) |
| `discoverer` | 추천 후보 수집·점수·큐 투입 ([paper-discovery](../research/paper-discovery.md)) |
| `prompts` | 프롬프트 받기·캐시·템플릿 채우기. 클라우드에서 현재(또는 지정) 버전을 받고, 오프라인이면 `data/prompts/` 캐시, 그것도 없으면 기본 파일 ([prompts](prompts.md)) |
| `cloud` (3단계) | 클라우드 API 클라이언트: 작업 가져오기, 하트비트, 결과 올리기 ([api](api.md)) |

## 3. 논문 한 편의 상태 흐름

### 3.1 목표 단계 (2026-12-06 요청)

논문마다 **어디까지 만들지** 골라요. 큐에 넣을 때 고르고(기본값은 설정 `default_target`), 나중에 올리거나 내릴 수 있어요. 결정 기록: [ADR 0011](../adr/0011-per-paper-target-stage.md).

| `target` | 만드는 것 | 단계 |
|---|---|---|
| `review` | 리뷰만 | fetch → review |
| `script` | 리뷰 + 대본 | fetch → review → script(writer → editor → 자동 검사) |
| `audio` | 팟캐스트까지 | fetch → review → script → audio |

- 실행 중에도 단계가 시작되기 직전에 저장된 목표를 다시 읽어요. 진행 중인 단계는 끝까지 마치고, 목표를 내렸다면 새 목표를 넘는 단계는 시작하지 않아요. 목표를 올렸다면 같은 실행에서 남은 단계를 이어 가요.
- 실행이 끝난 뒤 `review` → `audio`로 올리면 **남은 단계만** 큐에 다시 들어가요. 이미 만든 리뷰는 그대로 유지해요.
- `run --until`로 지정한 단계는 해당 실행의 목표로 유지해요.

### 3.2 단계별 상태

항목(Item) 하나에 단계마다 상태가 있어요.

```
단계 상태: pending → running → done
                  ↘ waiting_quota (언어 모델 엔진 한도, 시간 지나면 다시 pending)
                  ↘ needs_pdf (fetch만: PDF를 못 찾음, 사용자가 올리면 pending)
                  ↘ failed(attempts, error)  → 사용자가 "다시 시도" 또는 "다른 엔진으로"

항목 상태(화면용, 단계에서 계산):
  queued → in_progress(지금 단계) → ready(목표 단계까지 done) 
                                  ↘ blocked(needs_pdf / waiting_quota) ↘ failed
```

- 각 단계는 **멱등**: 이미 결과가 있으면 건너뜀. 실패한 단계부터 다시.
- `import`로 추가한 항목은 `fetch`와 가져온 단계를 `done`으로 기록하고 `imported: true`를 붙여요. 오디오를 가져온 항목은 대본을 생략하고, 리뷰를 고르지 않았으면 리뷰도 생략해요. 생략한 단계에는 `done`과 `imported: true`, `skipped: true`를 기록해요.
- 리뷰만 가져오면 대본·오디오가 `pending`이어서 목표를 올린 뒤 이어서 실행할 수 있어요. 대본 단계는 추출한 PDF 텍스트가 있으면 함께 써요. PDF를 가져오지 않았거나 텍스트 추출에 실패하면 리뷰만 써요. [CLI 가져오기](cli.md#413-import)
- **중지**: 사용자가 데스크톱 앱에서 중지하면 지금 단계는 `pending`으로 되돌리고(실패로 세지 않음) 작업 폴더를 지워요. 다음 실행 때 그 단계를 처음부터.

### 3.3 언제 도나: 6시간 tick 하나 + 수동 실행 (2026-12-06 사용자 결정)

따로 도는 "앞 단계 레인"은 두지 않아요. **6시간 스케줄의 `tick`이 돌 때 같이** 처리해요.

1. 큐 순서대로 `items_per_tick`편(기본 1)을 골라 이미 끝난 단계는 건너뛰고, 남은 단계를 목표까지 이어서 진행해요.
2. 언어 모델을 쓰는 단계는 시작 전에 엔진 남은 사용량을 확인하고, 기준 아래면 폴백하거나 멈춰요. 멈춘 이유는 화면에 보여요. [엔진 사용량과 폴백](engines.md)

**수동 실행**은 데스크톱 앱에서 항목의 ‘여기까지 실행’ 또는 상단의 ‘지금 실행’으로 시작해요. 항목 하나를 실행하는 명령은 `papercast-cli run --item <id>`예요. 리뷰 단계까지 한정하려면 `--until review`를 붙여요. 다음 스케줄 tick은 이미 된 단계를 건너뛰어요. iPhone에서는 ‘지금 바로’(tier 0)로 다음 tick 맨 앞에 넣을 수 있어요.

### 3.4 로컬 오디오 합성

- `audio.backend`에서 `qwen3`(기본값), `supertonic`, `fake`(테스트용)를 골라요. 두 음성 합성 백엔드 모두 줄별 음성을 캐시하고, 줄과 챕터 사이 쉼을 넣어 `episode.m4a`와 `timings.json`을 만들어요. [TTS 설치](../ops/deploy.md#tts-설치)
- `supertonic`은 Supertonic 3 Python SDK 1.3.1과 공식 모델 아카이브 리비전 `aafc6e32416a594460b32413efc49d7fe4ce6d46`을 써요. 첫 실행에 모델 약 400 MB를 내려받고, 이후에는 Hugging Face 로컬 캐시에서 읽어 ONNX Runtime으로 합성해요. [공식 아카이브 안내](https://github.com/supertone-oss-archive/supertonic#archive-locations)
- A는 릴리(여성, `F2.json`), B는 제임스(남성, `M2.json`)를 사용해요. 공식 아카이브에서 두 JSON 파일을 확인했어요. 원본 데모 소스는 404로 이름 매핑을 직접 검증하지 못했고, 두 공개 카탈로그의 표기가 일치해 이 매핑을 사용해요. [공식 음성 파일](https://huggingface.co/supertone-oss-archive/supertonic-3/tree/aafc6e32416a594460b32413efc49d7fe4ce6d46/voice_styles) · [음성 카탈로그 1](https://huggingface.co/q3146dq4/supertonic-3-fp16#voice-catalog) · [음성 카탈로그 2](https://huggingface.co/leok7v/supertonic#the-voices)
- Supertonic은 각 줄의 `tts_text`만 언어 `ko`, 속도 1.0으로 합성해요. 44.1 kHz 출력은 24 kHz 모노 PCM16으로 바꾸고 앞뒤 무음을 잘라 저장해요. 모델 리비전과 고정 음성 ID는 줄 캐시를 구분하는 데 써요.

쉼은 줄마다 앞 줄의 길이에 따라 길어져요(`_pause_frames`: 앞 줄 `tts_text`가 길수록 줄 뒤 쉼이 늘어나고 상한이 있어요). 한 줄 안의 문장 사이에도 0.4초 + 앞 문장 글자당 0.02초(`SENTENCE_GAP_MS`, 상한 1초) 쉬어요. 문장 단위 합성은 백엔드(Qwen3·Supertonic) 공통이에요.

줄별 WAV 캐시는 1.0배로 유지해요. 줄을 이어 붙이고 필요한 음량 정규화를 마친 뒤, 1.0배 이외의 `audio.speed`는 전체 WAV에 `ffmpeg atempo`로 한 번 적용해 음높이를 유지해요. `timings.json`의 시작·끝 시각과 전체 길이는 설정한 속도로 나눠 저장해요.

## 4. 기술 스택 (최소한으로)

- Python 3.12 + `uv`, CLI는 표준 `argparse` 또는 `typer`
- SQLite (표준 `sqlite3`)
- HTTP: `httpx`
- 로컬 음성 합성은 Qwen3 또는 Supertonic 3
- 설정: `config.toml` (표준 `tomllib`)
- 알림: `ntfy` HTTP POST 또는 macOS `osascript` ([delivery](delivery.md))

## 5. 폴더 구조 (안)

```
~/papercast/
├── README.md, docs/              # 이 기획 문서들 (저장소 전체 구조는 ../ops/deploy.md)
├── config.toml                   # 주기, 편수, 키워드, 모델, 알림 설정
├── prompts/                      # 기본 프롬프트(처음 값·비상용). 원본은 백엔드 (prompts.md)
│   ├── review.md  review_rules.md  rank.md  podcast.md   # review.md는 사용자가 기존 리뷰 지침을 붙여 넣는 파일
│   └── script-writer.md  script-editor.md   # 처음 내용은 POC팀 poc/prompts/
├── research/                     # 내가 지금 하는 연구 노트·초안 (추천의 기준)
├── inbox/                        # 직접 받은 PDF를 여기 넣으면 큐에 자동 추가/매칭
├── library/<paper-key>/
│   ├── meta.json  paper.pdf  review.md  episode.m4a  timings.json
├── data/papercast.db, data/prompts/   # 받아 둔 프롬프트 캐시
├── logs/
└── src/papercast/
```

`<paper-key>` 예: `2026-arxiv-2611.01234-attention-sinks` (연도-출처-ID-짧은 제목)
