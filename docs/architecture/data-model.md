# 데이터 모델

원본은 클라우드(DynamoDB 테이블 하나 + S3)에 두고, Mac 일꾼은 SQLite를 작업용 캐시로만 써요([overview](overview.md)).

## 1. 클라우드: DynamoDB 테이블 하나

| 항목 | 키 | 주요 필드 |
|------|----|-----------|
| Paper | `PAPER#<key>` | 제목, 저자, 연도, 학회, arXiv/DOI/S2 ID, 초록 |
| QueueItem | `USER#<id>` / `QUEUE#<position>` | paper, tier, 상태, 추가한 곳(manual/추천), 메모 |
| Recommendation | `USER#<id>` / `REC#<score>#<paper>` | 전략(S1~S5), 점수, 추천 이유, 숨김 여부 |
| Episode | `USER#<id>` / `EP#<done_at>` | paper, 오디오 방식(NotebookLM/TTS 엔진), 길이, S3 키(오디오·대본·리뷰), 재생 위치, 평점 |
| Job | `JOB#<id>` | 단계, 시도 횟수, 오류, `claimed_at`, `updated_at`, `expected_by`(이 단계가 끝나야 하는 시각) |
| Worker | `WORKER#<id>` / `HEARTBEAT` | `last_seen_at`, 일꾼 버전, 마지막 tick 결과, 다음 tick 예정 시각, 쿼터 상태(NotebookLM·Claude) |
| Alert | `ALERT#<kind>` / `<open_at>` | 워치독 알림 종류, 처음 보낸 시각, 마지막 보낸 시각, 해결 시각 (중복 방지용, [watchdog](../ops/watchdog.md)) |
| Device | `USER#<id>` / `DEVICE#<id>` | (나중) 앱 푸시 토큰, 플랫폼 |
| Prompt (버전) | `PROMPT#<kind>` / `V#<0007>` | 본문(템플릿), `sha256`, 메모, 만든 곳(desktop/iphone/cli/seed), 만든 시각, 이전 버전 번호 |
| Prompt (현재) | `PROMPT#<kind>` / `ACTIVE` | 현재 버전 번호, 바꾼 시각 (되돌리기 = 이 값만 바꿈). 지정 버전(pin)은 Settings에 |

Episode·Job에는 `made_with`(쓴 프롬프트 버전, 모델, 오디오 엔진·목소리)와, 다시 만들기 요청이면 `prompt_overrides`가 붙어요. 자세히는 [prompts](prompts.md).
| Settings | `USER#<id>` / `SETTINGS` | 키워드, arXiv 카테고리, 주기, 하루 편수, 기본 오디오 방식, 조용한 시간, 워치독 켜기·끄기, 프롬프트 지정 버전(`prompt_pins`) |

연구 노트(`research/`)는 개인 연구 내용이라 **클라우드에 올리지 않고** Mac에만 둬요. 클라우드에는 거기서 나온 검색 키워드만 올라가요.

S3 키: `papers/<key>/paper.pdf`, `episodes/<id>/{episode.m4a, script.md, script.vtt, review.md}`, `uploads/<uuid>.pdf`(데스크톱에서 끌어 놓은 PDF), (본문이 커질 때만) `prompts/<kind>/<version>.md`.

## 2. Mac 일꾼: SQLite (MVP의 큐, 플랫폼 단계에서는 캐시)

MVP(클라우드 전)에는 이 SQLite가 큐의 원본이에요. 클라우드로 옮긴 뒤에는 `papers`를 클라우드에서 받아 온 사본, 진행 상태, `http_cache`로만 써요.

```sql
papers(
  id TEXT PRIMARY KEY,          -- paper-key
  title, authors, year, venue,
  arxiv_id, doi, s2_id, openalex_id,
  pdf_url, source TEXT,         -- manual | rec:graph | rec:similar | rec:research | rec:keyword | rec:explore
  reason TEXT,                  -- 추천 이유 한 줄
  tier INTEGER,                 -- 0 고정, 1 수동, 2 연구 관련 추천, 3 일반 추천
  position REAL,                -- 같은 tier 안 순서 (사이 끼우기 쉬운 실수형)
  score REAL,
  status TEXT,                  -- queued, fetching, ..., done, failed, needs_pdf, skipped
  attempts INTEGER, last_error TEXT,
  notebook_id TEXT, created_at, done_at,
  rating INTEGER                -- +1 / -1 / NULL
)
runs(id, started_at, finished_at, trigger, result_json)   -- tick 실행 기록
```
