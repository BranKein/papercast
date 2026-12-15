# 단계별 엔진·모델 설정

사용자 요청(2026-12-06): LLM을 쓰는 단계마다 **Claude 또는 Codex**를 고르고 **모델까지** 정하기. 예: 둘 다 Claude, 둘 다 Codex, 리뷰는 Claude·대본은 Codex. 사용량 한도 확인과 폴백 규칙도 같이. 결정 기록: [ADR 0010](../adr/0010-per-stage-engines.md).

## 1. 단계

| 단계 (`stage`) | 하는 일 | 프롬프트 ([prompts](prompts.md)) | 지금 기본 (제안) |
|---|---|---|---|
| `review` | 논문 리뷰 마크다운 | `review_rules` + `review` | Claude |
| `script_writer` | 대본 초안(JSON) | `script_writer` | Codex |
| `script_expander` | 대본 채우기 패스(분량 부족 시, 작가·편집 뒤 합쳐 최대 2번) | `script_expander` | Codex (기본은 작가와 같게) |
| `script_editor` | 대본 편집 패스 | `script_editor` | Codex (기본은 작가와 같게) |
| `rank` | 추천 후보 랭킹 | `rank` | Claude |

- **"파이프라인 실행" 단계는 없어요**(2026-12-06 사용자 결정). 파이프라인은 Python 코드가 순서대로 돌리고, LLM은 리뷰·대본(작가·채우기·편집)·추천 랭킹에서만 불러요. 업로드한 PDF의 제목·저자는 PDF 메타데이터·첫 쪽 텍스트와 외부 API로 코드가 찾아요.
- 오디오(NotebookLM / 대본+TTS 엔진·목소리)는 LLM 엔진이 아니라 따로 설정해요([audio-script-tts](../research/audio-script-tts.md)).

## 2. 설정 모양

사용자 설정(`USER#<id>` / `SETTINGS`)의 `engines`. 데스크톱 앱 설정 > 엔진에서는 리뷰와 대본을 각각 고쳐요. 대본 카드는 `script_writer` 설정을 표시하고, 변경한 값을 `script_writer`, `script_expander`, `script_editor`에 함께 저장해요. 세 단계의 기존 설정이 서로 다르면 대본 카드에 안내해요.

```json
"engines": {
  "review":        {"engine": "claude", "model": "claude-opus-5-5", "fallback": "codex"},
  "script_writer": {"engine": "codex",  "model": null,              "fallback": "claude"},
  "script_expander": {"same_as": "script_writer"},
  "script_editor": {"same_as": "script_writer"},
  "rank":          {"engine": "claude", "model": "claude-sonnet-5-5", "fallback": null}
},
"engine_limits": {
  "claude": {"min_remaining_weekly_pct": 20, "min_remaining_5h_pct": 10},
  "codex":  {"min_remaining_weekly_pct": 20, "min_remaining_5h_pct": 10}
},
"fallback_models": {"claude": "claude-sonnet-5-5", "codex": null}
```

- `engine_limits`는 **남은 양 기준**이에요(2026-12-06 사용자 결정): "남은 주간 사용량이 20% 아래로 떨어지면 이 엔진으로 논문을 돌리지 않음". Claude·Codex 따로 정해요. 값은 제안.

- `model`은 각 CLI가 받는 이름 그대로(`claude --model`, `codex -m`). `null`이면 CLI 기본 모델. 폴백 엔진에 줄 모델은 `fallback_model`(일꾼 설정 `engines.<단계>.fallback_model`, 비면 그 CLI 기본)이에요.
- **"CLI 기본"이 무슨 모델인지는 설정 파일로 알 수 없어요.** 일꾼은 Claude를 `--setting-sources ""`, Codex를 `--ignore-user-config`로 불러서 `~/.claude/settings.json`·`~/.codex/config.toml`의 모델이 적용되지 않아요(실제로 config.toml에 적힌 모델과 달랐음). 그래서 실행 때마다 **응답에서 읽은 실제 모델**(Claude는 `--output-format json`의 `modelUsage`, Codex는 stderr 머리말의 `model:` 줄)을 `observed_models.json`에 기록하고, 설정 화면은 "CLI 기본 (claude-sonnet-5-5)"처럼 그 값을 보여 줘요. 아직 한 번도 안 돌렸으면 Codex는 `codex debug models` 목록의 첫 모델을 "추정"으로, Claude는 "아직 모름"으로 보여 줘요. 설정 화면의 모델·폴백 모델 드롭다운에서 CLI 기본이나 모델 이름을 고르면 바로 저장해요. 목록에 없는 저장값은 그대로 표시하고, 직접 입력을 고르면 고정 모델 이름을 적어 저장할 수 있어요.
- **모델 이름 검사**: 설정에 넣을 때 모양(영문·숫자·`.`·`_`·`:`·`/`·`[]`·`-`, 맨 앞은 영문·숫자, 100자 이하)을 검사해 CLI 인자 주입을 막아요. 목록에 없는 이름은 화면이 "목록에 없는 이름이에요"라고 알려 줘요(Claude는 `opus`·`sonnet`·`haiku` 또는 `claude-` 로 시작, Codex는 `codex debug models` 목록). 새 모델이 목록보다 먼저 나올 수 있어서 막지는 않아요.
- 앱은 **묶음 버튼**도 줘요: "모두 Claude", "모두 Codex", "리뷰 Claude · 대본 Codex(추천)". 누르면 위 값이 채워지고 리뷰와 대본을 각각 다시 바꿀 수 있어요.
- 작업이 claim될 때 그 시점 설정이 Job에 고정돼요(프롬프트 버전과 같은 방식). 에피소드의 `made_with.models`에 **실제로 쓴** 엔진·모델과 폴백 여부를 남겨요.
  - 일꾼은 단계 기록(`stages.review`, `stages.script`)에 `model`(요청한 모델, 비면 생략), `model_used`(응답에서 읽은 실제 모델, 모르면 생략), `fallback_used`, 부품별 `models`(`review`, `script_writer`, `script_expander`, `script_editor` — 각각 `engine`·`model`·`model_used`·`fallback_used`)를 남겨요. 클라우드 `made_with.models`는 이 `models`를 그대로 올리면 돼요(업로드는 아직 안 함). 응답에 모델명이 있으면 **요청값이 아니라 응답값**을 `model_used`로 써요.
  - 이 기록은 데스크톱 에피소드 상세와 `papercast-cli show/status`(JSON의 `stages`)에서 보여요. 대본 품질을 모델에 연결해서 볼 때 이걸 써요.
  - `rank` 단계는 아직 일꾼에 없어요(클라우드 쪽 계획). 생기면 같은 `models` 모양으로 기록해요.
- **에피소드 다시 만들기(제자리)**: 데스크톱 라이브러리 상세의 "다시 만들기"는 `papercast-cli remake <id> --from review|script|audio`를 불러요([cli.md](cli.md#remake)). 고른 단계부터 `pending`으로 돌리고, 이번 한 번만 쓸 엔진·모델을 `stages.<단계>.override`에 남겨요(설정 파일은 안 바뀜). 대본 override는 작가·늘리기·다듬기 세 부품에 모두 적용되고, 엔진을 바꾸면 모델은 비워 새 엔진의 CLI 기본을 써요. 새 엔진이 폴백과 같으면 폴백은 반대 엔진으로 바뀌어요. 화면에서 모델은 엔진을 고른 뒤에만 고를 수 있어요(엔진을 안 고르면 현재 설정 그대로). "늘리기·다듬기만 다시"는 일꾼이 부분 파이프라인을 지원하지 않아서 없어요. 라이브러리 상세의 "다른 버전으로 만들기"(D12)는 `--as-new`로 리뷰나 대본부터 새 큐 항목을 만들고, 원본의 실행 기록을 보존해요.

## 3. 같은 프롬프트를 두 엔진에

- 프롬프트 템플릿은 엔진과 상관없이 **하나**예요. 엔진마다 다른 것은 일꾼의 **엔진 어댑터**가 맡아요:
  - 입력: Claude는 `paper.pdf`를 Read로 읽을 수 있고, Codex는 `paper.txt`(일꾼이 `pdftotext`로 뽑음)를 읽어요. 일꾼은 둘 다 작업 폴더에 둬요. (Codex가 PDF를 직접 읽는지는 0단계 확인 항목)
  - 출력: 둘 다 표준 출력(Codex는 `--output-last-message` 파일)으로 받아 같은 검사기를 거쳐요.
  - 권한 플래그: [security](security.md) 3.1.
- 두 엔진의 결과 차이가 커서 엔진별로 문구를 바꿔야 하면, 그때 `review@codex`처럼 엔진별 변형 종류를 추가해요(지금은 안 만듦).

## 4. 사용량 확인

- 단계를 시작하기 직전에 그 엔진의 사용률을 읽어 **남은 양**(100 − 사용률)으로 바꿔요(5시간 창, 주간 창). 지금 개인 환경에는 `~/.claude/scripts/claude-usage.mjs`, `codex-usage.mjs`가 있지만, 남에게 나눠 줄 앱에서는 일꾼의 `usage` 모듈이 같은 일을 해요(읽는 방법은 구현 때 조사).
- 결과는 하트비트에 실어 보내요 → 데스크톱 상단 상태 칩, 워치독의 "쿼터 대기" 예외에 써요.
- 사용률을 못 읽으면(오류) 막지 않고 진행하되 "사용량 모름"으로 표시해요.

## 5. 폴백 규칙

데스크톱 설정에서 주 엔진은 Claude와 Codex 중에서 골라요. 새 주 엔진이 기존 폴백과 같으면 폴백을 다른 엔진으로 자동 전환해요. 폴백에서는 주 엔진과 다른 엔진이나 ‘없음’을 고를 수 있고, 이미 ‘없음’이면 주 엔진을 바꿔도 그대로 유지해요.

단계 하나를 돌릴 때 엔진 고르는 순서:

```
1. 주 엔진이 연결됨 + 남은 양 ≥ 기준 → 주 엔진
2. 아니면 fallback 엔진이 있고 연결됨 + 남은 양 ≥ 기준 → fallback 엔진 (fallback_models의 모델)
3. 둘 다 안 되면 → 이 단계는 waiting_quota, **이번 tick은 멈춤**(다음 tick 또는 창이 풀린 뒤 다시)
```

| 상황 | 처리 |
|---|---|
| 남은 사용량이 기준 아래 | 위 순서대로 폴백. 폴백도 막히면 `waiting_quota` + tick 멈춤, 하트비트에 "쿼터 대기". 화면에 **멈춘 이유**("Claude 남은 사용량 18% (기준 20%) — 수 23:00에 풀려요") |
| CLI가 "limit reached" 오류 | 한도 넘음과 같게 |
| 연결 안 됨(설치 안 됨·로그아웃) | 폴백, 그리고 앱에 "Claude 연결 끊김" 경고 |
| 결과 검사 실패(섹션 빠짐·JSON 깨짐) | 같은 엔진으로 1번 더 → 그래도 실패면 폴백 엔진으로 1번 → 그래도 실패면 `failed` |
| 시간 초과·기타 오류 | 같은 엔진으로 최대 2번(백오프) → `failed` |

- 한 엔진이 막혀도 그 엔진이 필요 없는 단계는 계속해요. 예: Claude가 기준 아래면 리뷰는 기다리고, Codex 대본은 이미 리뷰가 있는 논문부터 진행.
- 사용자는 언제든 **중지** 버튼으로 멈출 수 있어요([runner](runner.md) 1.1).
- 엔진 사용량과 별개로 **회원 등급의 하루 오디오 편수**에 닿으면 오디오 단계만 다음 날로 미뤄요. 리뷰·대본(LLM 단계)은 등급 한도에 묶이지 않고 엔진 남은 사용량 기준만 따라요(이유 `daily_limit`, [scheduling](../ops/scheduling.md) 2절).
- 폴백을 쓰면 결과 화면에 "Codex로 대신 만듦" 표시.
- 리뷰와 대본이 같은 엔진이 될 때 한 tick 안에서 리뷰를 먼저 해요(대본이 리뷰를 씀).

## 6. 연결 상태

데스크톱 앱 설정 > 연결에서 엔진마다 보여 줘요([runner](runner.md) 3절, 화면은 [design/screens](../design/screens.md)).

| 항목 | 확인 방법 (제안, 구현 때 CLI 버전에서 확인) |
|---|---|
| 설치 | `PATH`와 흔한 위치에서 `claude`, `codex` 찾기 + `--version` |
| 로그인 | Codex `codex login status`, Claude Code는 상태 명령이 있으면 그것, 없으면 시험 호출 결과 |
| 연결 테스트 | 빈 작업 폴더에서 "OK만 답해" 시험 호출, 걸린 시간·쓴 모델 표시 |
| 사용량 | 4절 값 (5시간·주간 막대) |
| `ANTHROPIC_API_KEY` | 환경에 있으면 경고 |
