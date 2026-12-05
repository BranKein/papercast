# 큐 우선순위와 스케줄링

> 저장 구조(SQLite 캐시, DynamoDB)는 [data-model](../architecture/data-model.md), 일꾼이 죽었는지 감시하는 건 [watchdog](watchdog.md).
> 2026-12-06: 실행 주체는 **데스크톱 앱의 백그라운드 서비스**([runner](../architecture/runner.md)). 논문마다 **목표 단계**(리뷰만 / 리뷰+대본 / 팟캐스트)를 고르고, 앞 단계와 오디오를 **두 레인**으로 나눠 돌려요([worker-pipeline](../architecture/worker-pipeline.md) 3절).

## 1. 우선순위

레인마다 다음 항목 = 그 레인 단계가 `pending`인 항목 중 **tier 오름차순 → position 오름차순 → score 내림차순**.

| tier | 의미 | 들어오는 길 |
|------|------|------------|
| 0 | 다음 회차에 무조건 | `papercast add --now` |
| 1 | 내가 넣은 것 | `papercast add <arXiv/DOI/URL/제목>`, `inbox/`에 PDF 넣기 |
| 2 | 내 연구 관련 추천 | Discoverer S3 |
| 3 | 그 밖의 추천 | Discoverer S1·S2·S4·S5 |

CLI (MVP)
```
papercast add 2611.01234 [--now] [--target review|script|audio] [--note "왜 읽는지"]
papercast list [--all]
papercast move <id> --to 1 | --before <id>
papercast skip <id> / remove <id>
papercast rate <id> +1|-1
papercast target <id> audio   # 목표 단계 바꾸기
papercast tick [--lane early|audio]   # 한 회차 실행 (없으면 두 레인 다)
papercast discover        # 추천 갱신
papercast status          # 쿼터·최근 실행·실패 요약
```

## 2. 실행 주기

| 작업 | 주기 | 내용 |
|------|------|------|
| `tick --lane audio` | **6시간마다** (예: 01·07·13·19시) | 생성 중인 것 회수 → 앞 단계가 끝난 `audio` 목표 항목 1편 오디오 생성 |
| `tick --lane early` | 큐가 바뀌면 바로(`early_stages=now`) 또는 엔진 사용률이 낮을 때(`idle`), 그리고 오디오 tick 끝에 | fetch·리뷰·대본을 목표 단계까지. 하루 앞 단계 편수 한도 |
| `discover` | 매일 1회 (예: 06시) | 후보 수집·점수·Claude 랭킹·큐 투입, 아침 추천 요약 알림 |
| `research-profile` | 주 1회 | `research/` 읽고 검색 쿼리 갱신 |
| `notebooklm auth refresh` | 매일 | 쿠키 세션 연장 |

기본 설정 = **오디오 6시간 × 1편 = 하루 최대 4편**. 리뷰·대본은 이 한도에 묶이지 않아요. 플랫폼 단계에서는 백엔드 설정(앱 설정 화면), MVP에서는 `config.toml`:
```toml
[schedule]
episodes_per_tick = 1
max_episodes_per_day = 4
quiet_hours = []            # 이 시간엔 알림 안 보냄 (생성은 함)

[pipeline]
default_target = "audio"    # review | script | audio
early_stages = "now"        # now | idle
max_early_per_day = 10

# 엔진별 한도·폴백은 engines.md (engines, engine_limits)
```

## 3. 쿼터·사용량 관리

- **NotebookLM**: 생성 실패가 한도 때문인지 에러로 구분 → 한도면 `generating` 대기로 두고 다음 tick에 재시도(백오프), 다른 오류면 attempts +1, 3회 실패 시 `failed` + 알림
- **Claude·Codex**: 단계 시작 직전에 그 엔진 사용률 확인 → 한도면 폴백 엔진, 그것도 막히면 `waiting_quota` ([engines](../architecture/engines.md) 4~5절)
- **외부 논문 API**: 클라이언트별 요청 간격(S2 1초, arXiv 3초), 응답 캐시(SQLite `http_cache` 테이블, 7일)
- 동시 실행 방지: `data/papercast.lock` 파일 잠금 (예약 작업과 수동 실행이 겹치지 않게)

## 4. 놓친 실행과 장애

- 데스크톱 앱은 깨어나면 놓친 오디오 실행을 확인해요([runner](../architecture/runner.md) 2절). 대안 트리거인 Claude Desktop 예약 작업은 앱이 다시 켜지거나 Mac이 깨면 최근 7일 안의 놓친 실행을 확인해요. 다만 몰아서 여러 번 돌지 않도록 `tick`은 **"마지막 성공 후 5시간 안 됐으면 생성은 건너뜀"** 규칙을 둠
- launchd는 잠들었던 동안의 `StartCalendarInterval` 실행을 깨어난 뒤 한 번 돌려줌 → 같은 규칙으로 보호
- 3회 연속 tick 실패 → "파이프라인 멈춤" 알림 (보통 NotebookLM 로그인 만료나 라이브러리 고장)
