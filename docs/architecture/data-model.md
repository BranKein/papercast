# 데이터 모델

원본은 클라우드(DynamoDB 테이블 하나 + S3)에 두고, Mac 일꾼은 SQLite를 작업용 캐시로만 써요([overview](overview.md)).

## 1. 클라우드: DynamoDB 테이블 하나

여러 사용자를 받을 수 있게 **사용자 데이터는 전부 `PK = USER#<user_id>` 아래**에 둬요([ADR 0008](../adr/0008-multi-user-and-own-tokens.md)). `user_id`는 토큰에서만 나와요([security](security.md) 4.5).

### 1.1 사용자 데이터 (`PK = USER#<id>`)

| 항목 | SK | 주요 필드 |
|---|---|---|
| Profile | `PROFILE` | 이메일, 이름, 가입 시각, 상태(active/suspended), **`tier`**(free/plus/pro), `tier_source`(manual, 나중에 subscription), `tier_expires_at`(지금 비움), **`role`**(user/admin), 저장 용량 사용량(바이트) |
| Settings | `SETTINGS` | 키워드, arXiv 카테고리, 주기, 하루 오디오 편수(등급 한도 안), 기본 오디오 방식, 조용한 시간, 워치독, ntfy 토픽, 프롬프트 지정 버전(`prompt_pins`), **`engines`·`engine_limits`**([engines](engines.md)), **`default_target`**, `items_per_tick` |
| Item (큐 항목) | `ITEM#<id>` | paper key, **`target`**(review/script/audio), **`stages`**(단계별 상태·시도·오류·결과 S3 키), tier, position(실수형), 추가한 곳, 메모, `prompt_overrides`, 만든 시각 |
| Recommendation | `REC#<id>` | paper key, 출처(`citation`·`keyword`·`venue`, 화면에 보이는 3가지), 전략 신호(S1~S5), 점수, 추천 이유, 숨김 |
| Episode | `EP#<id>` | item id, 오디오 방식·엔진·목소리, 길이, S3 키(오디오·대본·리뷰), 재생 위치, 평점, `made_with` |
| Job | `JOB#<id>` | item id, **stage**, 상태, `trigger`(schedule/manual), 시도, 오류, `claimed_by`(device id), `claimed_at`, `updated_at`, `expected_by`, 고정된 프롬프트 버전·엔진 설정 |
| Device | `DEVICE#<id>` | 이름, 종류(worker/iphone), 비밀 해시, 상태(active/revoked), 등록 시각, 마지막 연결, 일꾼 버전, 앱 푸시 토큰(나중) |
| Heartbeat | `HEARTBEAT#<device_id>` | `last_seen_at`, 마지막 실행 결과, 다음 실행 예정, `trigger`, 쿼터 상태(NotebookLM·엔진별 사용률), 연결 상태 |
| Session | `SESSION#<family_id>` | refresh 토큰 현재 해시, 회전 횟수, 만든 시각, 마지막 사용, 기기 이름, 끊긴 시각 |
| Prompt (버전) | `PROMPT#<kind>#V#<0007>` | 본문, `sha256`, 메모, 만든 곳, 만든 시각, 이전 버전 |
| Prompt (현재) | `PROMPT#<kind>#ACTIVE` | 현재 버전 번호, 바꾼 시각 |
| Alert | `ALERT#<kind>[#<job>]` | 워치독 알림 처음·마지막 보낸 시각, 해결 시각 ([watchdog](../ops/watchdog.md)) |
| Audit | `AUDIT#<시각>#<id>` | 종류, 기기, IP 앞부분, 내용 요약. TTL 1년 ([security](security.md) 4.7) |
| Feed | `FEED` | RSS 토큰 해시, 만든 시각 |
| Usage | `USAGE#<yyyy-mm-dd>` | **`episodes_uploaded`**(그날 올라간 오디오 수, 등급 하루 한도. 리뷰·대본만은 안 셈), 다시 만들기 수, 큐 추가·업로드·서명 URL 수 (TTL 90일, 운영자 사용량 보기용) |

Episode·Job에는 `made_with`(쓴 프롬프트 버전, **실제 쓴 엔진·모델과 폴백 여부**, 오디오 엔진·목소리)가 붙어요. 자세히는 [prompts](prompts.md).

### 1.2 찾아보기 항목 (사용자 밖)

| 항목 | 키 | 쓰임 |
|---|---|---|
| Paper | `PAPER#<key>` / `META` | 공개 메타데이터(제목, 저자, 연도, 학회, arXiv/DOI/S2 ID, 초록). 백엔드가 외부 API 값으로만 채움, 사용자 사이 공유 |
| Google 계정 | `GOOGLE#<sub>` / `USER` | → user_id |
| 초대·등급 미리 지정 | `INVITE#<email>` / `INVITE` | 등급, 메모, 지정한 운영자, 시각. 그 이메일로 처음 가입하면 이 등급 ([membership](../product/membership.md)) |
| 등급 정의 | `CONFIG#TIERS` / `V#<n>` | 등급별 하루 오디오 편수·저장 용량·보관 기간·기기 수·다시 만들기 수 |
| 가입 스위치 | `CONFIG#SIGNUP` / `STATE` | 새 가입 열림/막힘 |
| 관리자 감사 | `ADMIN_AUDIT#<yyyy-mm>` / `<시각>#<id>` | 운영자, 대상 사용자, 행동, 이전·이후 값 |
| refresh 토큰 | `RTOKEN#<hash>` / `SESSION` | → user_id, family_id (TTL 30일) |
| 기기 비밀 | `DTOKEN#<hash>` / `DEVICE` | → user_id, device_id |
| RSS 토큰 | `FEEDTOKEN#<hash>` / `FEED` | → user_id |

운영자 사용자 목록·이메일 찾기용 GSI2: `GSI2PK = USERS`, `GSI2SK = <email>`(Profile에만).
워치독이 사용자를 돌 수 있게 GSI 하나: `GSI1PK = WORKERS`, `GSI1SK = <last_seen_at>`(Heartbeat 항목에만).

연구 노트(`research/`)는 **클라우드에 올리지 않고** Mac에만 둬요. 클라우드에는 거기서 나온 검색 키워드만 올라가요.

### 1.3 S3

모든 키는 `u/<user_id>/` 아래예요. 클라이언트가 키를 고르지 않고 서버가 만들어요([security](security.md) 4.3).

```
u/<user_id>/items/<item_id>/paper.pdf  paper.txt  review.md  script.json  script.md  script.vtt
u/<user_id>/episodes/<episode_id>/episode.m4a
u/<user_id>/uploads/<uuid>.pdf          # 데스크톱에서 끌어 놓은 PDF
u/<user_id>/prompts/<kind>/<version>.md # 본문이 커질 때만
```
PDF는 사용자마다 따로 저장해요(같은 논문이라도 공유하지 않음 — 저작권·개인 업로드 때문).

### 1.4 재생 진행 상태 동기화

향후 백엔드는 사용자별 에피소드의 재생 진행 상태를 저장해요. 동기화 필드는 `episode_id`(에피소드 ID), `position_sec`(재생 위치, 초), `state`(`in_progress` 또는 `finished`), `updated_at`(갱신 시각), `device_id`(기기 ID)예요. 서로 다른 기기에서 기록이 오면 `updated_at`이 가장 최신인 기록을 반영해요.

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
  target TEXT,                  -- review | script | audio
  stages TEXT,                  -- JSON: 단계별 상태 (worker-pipeline 3.2)
  attempts INTEGER, last_error TEXT,
  notebook_id TEXT, created_at, done_at,
  rating INTEGER                -- +1 / -1 / NULL
)
runs(id, started_at, finished_at, trigger, result_json)   -- tick 실행 기록
```

### 2.1 가져온 항목

현재 워커 큐의 `items` 테이블에서 가져온 항목은 `source_kind`가 `import`이고 `source_ref`는 가져올 때 쓴 제목이에요. `stages`의 각 단계 객체에는 `state`와 함께 선택 필드 `imported`와 `skipped`를 둘 수 있어요. 가져온 항목의 `fetch`와 입력 파일에 해당하는 단계는 `{"state": "done", "imported": true}`예요. 가져오기 때문에 생략한 단계는 `{"state": "done", "imported": true, "skipped": true}`예요.

`library/<id>/meta.json`에는 `imported_parts` 배열을 저장해요. 실제로 받은 파일 종류만 `audio`, `review`, `pdf` 순서로 담아요. 예를 들어 리뷰와 PDF를 가져오면 `{"imported_parts": ["review", "pdf"]}`예요. [CLI 가져오기](cli.md#413-import)

### 2.2 로컬 재생 진행 상태

워커 DB 스키마 v3은 `items.id`별로 재생 기록 한 행을 저장해요. 재생 기록이 없는 항목에는 행이 없어요. 항목을 삭제하면 재생 기록도 함께 삭제돼요.

| `listening` 필드 | 저장 값 |
|---|---|
| `item_id` | 기본 키이자 `items.id`를 참조하는 외래 키. `ON DELETE CASCADE` 적용 |
| `state` | `in_progress` 또는 `finished` |
| `position_s` | 재생 위치(초, 0 이상의 실수) |
| `duration_s` | 오디오 길이(초, 모르면 `NULL`) |
| `updated_at` | UTC ISO 8601 갱신 시각 |
| `device_id` | 첫 재생 기록을 저장할 때 생성해 `<home>/device_id`에 보관하는 UUID v4의 16진수 문자열 |

기존 v1 또는 v2 DB를 v3으로 올리기 전에 SQLite 백업 API로 같은 폴더에 `papercast.db.v1.bak` 또는 `papercast.db.v2.bak`를 한 번 만들어요. 해당 백업이 이미 있으면 그대로 두고, 백업을 만들 수 없어도 마이그레이션을 진행해요. [CLI 재생 진행 상태](cli.md#progress)
