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
| `pipeline` | 실행 보조: 끌어 올린 PDF에서 제목·저자 읽기, 실패 원인 한 줄 요약 | 코드에 내장 | 리뷰와 같은 엔진 |

- `pipeline`은 해석이에요. 실행 자체(큐 가져오기·다운로드·업로드)는 데스크톱 앱과 Python 코드가 하고 LLM이 필요 없어서([runner](runner.md)), "파이프라인 실행"에 엔진을 고르는 뜻이 **대안 트리거(Claude Desktop 예약 작업 / Codex 자동화)에서 어느 에이전트가 `papercast tick`을 부르나**인지, 위처럼 **작은 보조 작업**인지 사용자 확인이 필요해요([roadmap](../product/roadmap.md) 3절).
- 오디오(NotebookLM / 대본+TTS 엔진·목소리)는 LLM 엔진이 아니라 따로 설정해요([audio-script-tts](../research/audio-script-tts.md)).

## 2. 설정 모양

사용자 설정(`USER#<id>` / `SETTINGS`)의 `engines`. 데스크톱 앱 설정 > 엔진에서 고쳐요.

```json
"engines": {
  "review":        {"engine": "claude", "model": "claude-opus-5-5", "fallback": "codex"},
  "script_writer": {"engine": "codex",  "model": null,              "fallback": "claude"},
  "script_expander": {"same_as": "script_writer"},
  "script_editor": {"same_as": "script_writer"},
  "rank":          {"engine": "claude", "model": "claude-sonnet-5-5", "fallback": null},
  "pipeline":      {"same_as": "review"}
},
"engine_limits": {
  "claude": {"weekly_max_pct": 70, "five_hour_max_pct": 90},
  "codex":  {"weekly_max_pct": 80, "five_hour_max_pct": 90}
},
"fallback_models": {"claude": "claude-sonnet-5-5", "codex": null}
```

- `model`은 각 CLI가 받는 이름 그대로(`claude --model`, `codex -m`). `null`이면 CLI 기본 모델.
- 앱은 **묶음 버튼**도 줘요: "모두 Claude", "모두 Codex", "리뷰 Claude · 대본 Codex(추천)". 누르면 위 값이 채워지고 단계별로 다시 바꿀 수 있어요.
- 작업이 claim될 때 그 시점 설정이 Job에 고정돼요(프롬프트 버전과 같은 방식). 에피소드의 `made_with.models`에 **실제로 쓴** 엔진·모델과 폴백 여부를 남겨요.

## 3. 같은 프롬프트를 두 엔진에

- 프롬프트 템플릿은 엔진과 상관없이 **하나**예요. 엔진마다 다른 것은 일꾼의 **엔진 어댑터**가 맡아요:
  - 입력: Claude는 `paper.pdf`를 Read로 읽을 수 있고, Codex는 `paper.txt`(일꾼이 `pdftotext`로 뽑음)를 읽어요. 일꾼은 둘 다 작업 폴더에 둬요. (Codex가 PDF를 직접 읽는지는 0단계 확인 항목)
  - 출력: 둘 다 표준 출력(Codex는 `--output-last-message` 파일)으로 받아 같은 검사기를 거쳐요.
  - 권한 플래그: [security](security.md) 3.1.
- 두 엔진의 결과 차이가 커서 엔진별로 문구를 바꿔야 하면, 그때 `review@codex`처럼 엔진별 변형 종류를 추가해요(지금은 안 만듦).

## 4. 사용량 확인

- 단계를 시작하기 직전에 그 엔진의 사용률을 읽어요(5시간 창, 주간 창). 지금 개인 환경에는 `~/.claude/scripts/claude-usage.mjs`, `codex-usage.mjs`가 있지만, 남에게 나눠 줄 앱에서는 일꾼의 `usage` 모듈이 같은 일을 해요(읽는 방법은 구현 때 조사).
- 결과는 하트비트에 실어 보내요 → 데스크톱 상단 상태 칩, 워치독의 "쿼터 대기" 예외에 써요.
- 사용률을 못 읽으면(오류) 막지 않고 진행하되 "사용량 모름"으로 표시해요.

## 5. 폴백 규칙

단계 하나를 돌릴 때 엔진 고르는 순서:

```
1. 주 엔진이 연결됨 + 한도 아래 → 주 엔진
2. 아니면 fallback 엔진이 있고 연결됨 + 한도 아래 → fallback 엔진 (fallback_models의 모델)
3. 둘 다 안 되면 → 이 단계는 waiting_quota (다음 tick 또는 창이 풀린 뒤 다시)
```

| 상황 | 처리 |
|---|---|
| 사용 한도(주간·5시간) 넘음 | 위 순서대로 폴백. 폴백도 막히면 `waiting_quota`, 하트비트에 "쿼터 대기" |
| CLI가 "limit reached" 오류 | 한도 넘음과 같게 |
| 연결 안 됨(설치 안 됨·로그아웃) | 폴백, 그리고 앱에 "Claude 연결 끊김" 경고 |
| 결과 검사 실패(섹션 빠짐·JSON 깨짐) | 같은 엔진으로 1번 더 → 그래도 실패면 폴백 엔진으로 1번 → 그래도 실패면 `failed` |
| 시간 초과·기타 오류 | 같은 엔진으로 최대 2번(백오프) → `failed` |

- 한 엔진이 막혀도 다른 단계는 계속해요. 예: Claude가 한도면 리뷰는 기다리고, Codex 대본은 이미 리뷰가 있는 논문부터 진행.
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
