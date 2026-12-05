# 05. 큐와 스케줄링

## 1. 큐 데이터 모델 (SQLite)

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

## 2. 우선순위

다음 논문 = `status='queued'` 중 **tier 오름차순 → position 오름차순 → score 내림차순**.

| tier | 의미 | 들어오는 길 |
|------|------|------------|
| 0 | 다음 회차에 무조건 | `papercast add --now` |
| 1 | 내가 넣은 것 | `papercast add <arXiv/DOI/URL/제목>`, `inbox/`에 PDF 넣기 |
| 2 | 내 연구 관련 추천 | Discoverer S3 |
| 3 | 그 밖의 추천 | Discoverer S1·S2·S4·S5 |

CLI (MVP)
```
papercast add 2611.01234 [--now] [--note "왜 읽는지"]
papercast list [--all]
papercast move <id> --to 1 | --before <id>
papercast skip <id> / remove <id>
papercast rate <id> +1|-1
papercast tick            # 한 회차 실행
papercast discover        # 추천 갱신
papercast status          # 쿼터·최근 실행·실패 요약
```

## 3. 실행 주기

| 작업 | 주기 | 내용 |
|------|------|------|
| `tick` | **6시간마다** (예: 01·07·13·19시) | 생성 중인 것 회수 → 다음 1편 처리 → lookahead로 다음 편 리뷰 미리 |
| `discover` | 매일 1회 (예: 06시) | 후보 수집·점수·Claude 랭킹·큐 투입, 아침 추천 요약 알림 |
| `research-profile` | 주 1회 | `research/` 읽고 검색 쿼리 갱신 |
| `notebooklm auth refresh` | 매일 | 쿠키 세션 연장 |

기본 설정 = **6시간 × 1편 = 하루 최대 4편**. `config.toml`에서 바꿈:
```toml
[schedule]
episodes_per_tick = 1
max_episodes_per_day = 4
quiet_hours = []            # 이 시간엔 알림 안 보냄 (생성은 함)

[budget]
claude_weekly_max_pct = 70  # 넘으면 리뷰 생성 멈춤 (NotebookLM만 진행)
lookahead_reviews = 1
```

## 4. 쿼터·사용량 관리

- **NotebookLM**: 생성 실패가 한도 때문인지 에러로 구분 → 한도면 `generating` 대기로 두고 다음 tick에 재시도(백오프), 다른 오류면 attempts +1, 3회 실패 시 `failed` + 알림
- **Claude**: tick 시작 때 이미 있는 `node ~/.claude/scripts/claude-usage.mjs --json`으로 주간 사용률 확인 → 기준 넘으면 리뷰 단계 건너뜀
- **외부 논문 API**: 클라이언트별 요청 간격(S2 1초, arXiv 3초), 응답 캐시(SQLite `http_cache` 테이블, 7일)
- 동시 실행 방지: `data/papercast.lock` 파일 잠금 (예약 작업과 수동 실행이 겹치지 않게)

## 5. 놓친 실행과 장애

- Claude Desktop 예약 작업은 앱이 다시 켜지거나 Mac이 깨면 최근 7일 안의 놓친 실행을 확인해요. 다만 몰아서 여러 번 돌지 않도록 `tick`은 **"마지막 성공 후 5시간 안 됐으면 생성은 건너뜀"** 규칙을 둠
- launchd는 잠들었던 동안의 `StartCalendarInterval` 실행을 깨어난 뒤 한 번 돌려줌 → 같은 규칙으로 보호
- 3회 연속 tick 실패 → "파이프라인 멈춤" 알림 (보통 NotebookLM 로그인 만료나 라이브러리 고장)
