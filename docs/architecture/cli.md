# papercast-cli: 일꾼의 명령줄 계약

사용자 요청(2026-12-06): **Rust GUI 없이도** 큐에 논문을 넣고, 6시간마다 스케줄이 돌고, 리뷰·음성까지 만들 수 있게. 다른 Claude·Codex 세션이 `papercast-cli add paper.pdf --target audio --json`처럼 PDF를 넘겨줄 수도 있게. 데스크톱 앱(GUI)은 나중에 **이 CLI를 부르는 얇은 껍데기**예요([runner](runner.md), [ADR 0009](../adr/0009-desktop-app-runs-worker.md)). 일꾼 로직을 Rust에 다시 짜지 않아요.

이 문서가 **계약**이에요. 구현(`worker/`)과 호출하는 쪽(GUI, 다른 에이전트, launchd)은 여기 적힌 것만 믿어요. 값은 "제안"이 붙은 곳 말고는 구현 전에 확정이에요.

## 1. 공통 규칙

- 패키지 이름 `papercast`, 콘솔 스크립트 `papercast-cli`(`uv run papercast-cli …` 또는 설치된 경로). Python 3.12 + uv, 표준 라이브러리 위주(`argparse`, `sqlite3`, `urllib`, `tomllib`).
- **모든 명령은 비대화형**이에요. 묻지 않고, 터미널(TTY)이 없어도 돼요.
- `--json`: 표준 출력에 **JSON 객체 하나**만 찍어요(2절). 없으면 사람이 읽는 짧은 글. 진단 로그는 항상 표준 오류(stderr).
- `--events jsonl`(`tick`, `run`만): 표준 출력에 **이벤트 한 줄씩**(3절). 이때 `--json`은 안 써요(마지막 `finished` 이벤트가 결과).
- `--home <경로>`(또는 환경 변수 `PAPERCAST_HOME`): 데이터 폴더. 기본 `~/Library/Application Support/Papercast/`(제안). 테스트는 임시 폴더를 써요.
- 모든 JSON·이벤트에는 `"v": 1`(스키마 버전)이 있어요. 필드는 **추가만** 하고 이름·뜻은 바꾸지 않아요(바꾸면 `v` 올림).
- 비밀 값은 출력하지 않아요. 환경 변수 `ANTHROPIC_API_KEY`가 있으면 엔진 실행 때 자식에게 넘기지 않고, `status`에 경고만 해요([security](security.md) 3.1).

### 1.1 데이터 폴더 (제안)

```
<home>/
├── config.toml              설정(엔진·한도·기본 목표·간격). 없으면 기본값
├── papercast.db             SQLite 큐·단계 상태·실행 기록·재생 진행 상태
├── device_id                첫 재생 기록을 저장할 때 만든 기기 식별자
├── papercast.lock           파일 잠금(flock) + {pid, run_id, trigger, started_at} JSON
├── library/<id>/            paper.pdf  paper.txt  review.md  script.json  script.md  episode.m4a  timings.json  meta.json
├── jobs/<job_id>/           엔진 작업 폴더(끝나면 지움)
├── tmp/                     tts-sample.m4a
├── prompts/                 프롬프트 캐시(나중에 백엔드에서 받은 것)
└── logs/                    papercast.jsonl(실행 로그, 아래 "실행 로그" 절), launchd.log. 프롬프트·논문 전문은 안 남김
```

`<id>`는 항목 id(아래)예요. 같은 논문을 두 번 넣으면 같은 항목이에요(중복 방지).

### 1.2 항목 id

| 넣은 것 | id | 예 |
|---|---|---|
| arXiv ID·주소 | `arxiv-<id>` (버전 접미사 `vN` 뗌) | `arxiv-2611.01234` |
| DOI | `doi-<소문자 DOI, / 를 _ 로>` | `doi-10.1145_3411764.3445518` |
| PDF 파일 | `pdf-<파일 sha256 앞 12자>` | `pdf-3fa9c1d2e4ab` | — 제목 기본값은 파일명(확장자 제외)
| 그 밖의 URL | `url-<URL sha256 앞 12자>` | `url-91c0d7a3b2ef` |
| 가져온 파일 | `import-<제목과 입력 파일 바이트 sha256 앞 12자>` | `import-3fa9c1d2e4ab` |

## 2. 출력 모양 (`--json`)

성공:

```json
{"v": 1, "ok": true, "data": { ... }}
```

실패(종료 코드 0이 아님):

```json
{"v": 1, "ok": false, "error": {"code": "not_found", "message": "item arxiv-2611.01234 does not exist"}}
```

`message`는 영어 한 줄(진단용). 화면에 보여 줄 글은 호출하는 쪽이 `code`를 보고 만들어요.

### 2.1 종료 코드

| 코드 | `error.code` | 뜻 |
|---|---|---|
| 0 | — | 성공(할 일이 없어도 성공) |
| 1 | `error` | 예상 못 한 오류 |
| 2 | `usage` | 명령·인자 잘못(argparse) |
| 3 | `not_found` | 항목·단계가 없음 |
| 4 | `busy` | 다른 일꾼이 실행 중(잠금) |
| 5 | `stopped` | 이번 실행이 **사용량 때문에 멈춤**(`tick`·`run`, 4.7). 작업은 이어서 할 수 있음 |
| 6 | `partial` | 일부 항목·단계가 실패(`failed`). 나머지는 진행됨 |
| 7 | `needs_input` | 사람이 PDF를 줘야 함(`needs_pdf`) 등으로 지정한 단계까지 못 감 |

`tick`·`run`에서 결과가 섞이면(예: 실패도 있고 멈춤도 있음) **번호가 큰 쪽**을 종료 코드로 써요(이 예는 6).

### 2.2 항목(Item) 객체

`add`·`list`·`show` 등이 같은 모양을 돌려줘요.

```json
{
  "id": "arxiv-2611.01234",
  "title": "Attention Sinks in …",
  "authors": [],
  "year": null,
  "venue": null,
  "source": {"kind": "arxiv", "ref": "2611.01234"},
  "target": "audio",
  "status": "in_progress",
  "stages": {
    "fetch":  {"state": "done"},
    "review": {
      "state": "done", "engine": "claude", "model": "opus",
      "model_used": "claude-opus-5-5", "fallback_used": false,
      "override": {"engine": null, "model": "opus"},
      "models": {
        "review": {"engine": "claude", "model": "opus", "model_used": "claude-opus-5-5", "fallback_used": false}
      }
    },
    "script": {"state": "running"},
    "audio":  {"state": "pending"}
  },
  "position": 1.0,
  "tier": 1,
  "note": null,
  "files": {"pdf": "library/arxiv-2611.01234/paper.pdf", "review": "library/arxiv-2611.01234/review.md", "script": null, "audio": null, "timings": null},
  "listening": null,
  "sync": null,
  "created_at": "2026-12-06T08:55:00Z",
  "updated_at": "2026-12-06T09:00:02Z"
}
```

- 저자(`authors`)를 모르면 `[]`, 연도(`year`)와 학회·저널(`venue`)을 모르면 `null`로 표시해요. 값을 추측해서 채우지 않아요.
- `target`: `review` | `script` | `audio` ([worker-pipeline](worker-pipeline.md) 3.1). `files`의 경로는 `<home>` 기준 상대 경로, 아직 없으면 `null`.
- `stages.<단계>.state`: `pending` | `running` | `done` | `waiting_quota` | `needs_pdf`(fetch만) | `failed` | `skipped`. `failed`·`waiting_quota`에는 `error`(짧은 글)·`resets_at`(있으면)이 붙어요.
- `review`와 `script`의 단계 기록에는 폴백 사용 여부(`fallback_used`)와 부품별 기록(`models`)이 들어가요. 요청 모델이 CLI 기본값이면 `model`을, 응답에서 실제 모델을 확인할 수 없으면 `model_used`를 생략해요. `models` 안의 두 모델 필드는 같은 경우에 `null`이에요. `script`의 최상위 엔진과 모델은 writer 기준이고, 폴백은 어느 부품에서든 사용하면 `true`예요. `models`에는 실행된 `script_writer`, `script_editor`만 들어가요.
- `status`(단계에서 계산): `queued`(아직 아무 단계도 시작 안 함) | `in_progress` | `ready`(목표 단계까지 `done`) | `blocked`(`needs_pdf`·`waiting_quota`) | `failed`.
- 단계 이름은 `fetch`, `review`, `script`, `audio`예요. 앞으로 실행할 단계는 목표 밖이어도 `pending`으로 둬요.
- 가져온 단계와 가져오기로 건너뛴 단계에는 `state: "done"`과 `imported: true`가 붙어요. 실행을 생략했고 결과 파일도 없는 단계에는 `skipped: true`가 함께 붙어요. `state`의 값으로 쓰는 `skipped`는 예약 상태예요.
- `listening`은 재생 기록이 없으면 `null`이에요. 기록이 있으면 `state`(`in_progress` 또는 `finished`), `position_s`(초), `duration_s`(초 또는 `null`), `updated_at`(UTC 시각)이 들어가요. 가져온 오디오에도 같은 형식을 써요.

- `sync`는 업로드 기록이 없거나 깨졌으면 `null`이에요. 기록이 있으면 `state`(`uploaded`·`pending`·`failed`), `error`(짧은 코드 또는 `null`), `uploaded_at`(UTC 시각 또는 `null`)만 들어가요. 해시와 파일별 내부 기록은 노출하지 않아요.

#### 대본 줄별 재생 시각

오디오를 만들면 `episode.m4a` 옆에 `timings.json`을 저장하고, 항목의 `files.timings`에 상대 경로를 돌려줘요.

```json
{"version": 1, "duration_s": 3.52, "lines": [{"start_s": 0.0, "end_s": 3.52, "speaker": "릴리", "text": "오늘의 논문을 살펴볼게요."}]}
```

`lines`에는 `script.json`과 같은 순서로 대본 줄마다 시작·끝 시각과 `speaker`(표시 이름), `text`(본문)가 들어가요. 화자와 본문은 `script.md`에 쓰인 문자열과 같아요. `version`은 1을 유지해요. 시각과 전체 길이는 초 단위이며 소수점 셋째 자리까지 반올림해요. 첫 줄은 0초에 시작하고, 줄 사이에 삽입한 무음은 이전 줄의 끝과 다음 줄의 시작 사이에 들어가요. 마지막 줄의 끝은 `duration_s`와 같아요.

## 3. 이벤트 (`--events jsonl`)

한 줄에 JSON 하나, 줄마다 바로 flush. 모든 줄에 `v`, `ts`(UTC ISO 8601), `run_id`가 있어요.

| `event` | 때 | 주요 필드 |
|---|---|---|
| `started` | 실행 시작 | `trigger`(`schedule`·`manual`·`launchd`·`app`·`agent`), `mode`(`tick`·`run`), `pid` |
| `item` | 항목 하나 시작·끝 | `item`, `state`(`started`·`finished`), `status` |
| `stage` | 단계 상태 바뀜 | `item`, `stage`, `state`, `pct`(모르면 생략), `engine`, `model`, `model_used`, `fallback_used`, `elapsed_s` |
| `stopped` | 사용량·한도로 멈춤 | `reason`(`usage_low`·`daily_limit`·`limit_reached`), `engine`, `remaining_pct`, `threshold_pct`, `resets_at` |
| `warning` | 계속 가는 경고 | `code`(예: `api_key_in_env`, `usage_unknown`), `message` |
| `finished` | 실행 끝(항상 마지막 줄) | `exit_code`, `summary`: `{items_started, stages_done, stages_failed, stopped}` |

- `warning` 코드 `episode_long`: 완성된 오디오가 30분(1800초)을 초과했어요. 오디오 단계는 `done`으로 유지해요.

앱·에이전트는 `finished`가 안 오고 프로세스가 끝나면 **비정상 종료**로 봐요. `stopped`의 예: `{"event":"stopped","reason":"usage_low","engine":"claude","remaining_pct":12,"threshold_pct":15,"resets_at":"2026-12-06T14:00:00Z"}`([runner](runner.md) 1.1).

## 4. 명령

### 4.1 `add <ref>…`

```
papercast-cli add <ref>… [--target review|script|audio] [--tier N | --now] [--note TEXT] [--json]
```

- `<ref>`: PDF 파일 경로 / arXiv ID(`2611.01234`, `arXiv:2611.01234v2`, arxiv.org 주소) / DOI(`10.1145/…`, doi.org 주소) / 그 밖의 URL. 여러 개 가능.
- PDF 파일은 `library/<id>/paper.pdf`로 **복사**하고 `fetch`를 바로 `done`으로. 나머지는 `fetch`가 `pending`(다음 실행 때 받음, 4.7).
- `--target` 기본은 설정 `default_target`(6절, 기본값 제안 `review`). `--tier` 기본 1(수동), `--now`는 `--tier 0`(다음 실행 맨 앞). `--note`는 메모.
- 이미 있는 항목이면 새로 만들지 않고 그 항목을 돌려줘요(`data.created: false`). 목표가 지금보다 낮으면 그대로 두고, 높으면 올려요.
- 출력: `{"items": [Item…], "created": [true, false, …]}`. 하나라도 실패하면 나머지는 처리하고 종료 코드 1, `data.errors`에 `{ref, code, message}`.

예: `papercast-cli add ~/Downloads/paper.pdf --target audio --json`

### 4.2 `list`

```
papercast-cli list [--status queued|in_progress|ready|blocked|failed] [--target T] [--limit N] [--json]
```

큐 순서(`tier` 오름차순, `position` 오름차순)로. 출력: `{"items": [Item…], "total": N}`.

### 4.3 `show <id>`

항목 하나와 `stages` 자세히, 최근 실행 기록 5개: `{"item": Item, "runs": [{"run_id","started_at","finished_at","trigger","result"}…]}`. 없으면 3.

### 4.4 `move`, `target`, `retry`, `remake`, `remove`

| 명령 | 하는 일 | 출력 `data` |
|---|---|---|
| `engines` | 엔진 설치 여부와 기본·선택 가능 모델 조회 | `{"engines": {…}}` (4.16 참고) |
| `move <id> (--top \| --after <id2> \| --tier N)` | 큐 순서 바꿈(`position`은 실수형, 사이 끼우기) | `{"item": Item}` |
| `target <id> review\|script\|audio` | 목표 단계 바꿈. 올리면 남은 단계만 다시 대기, 내려도 이미 만든 결과는 그대로 | `{"item": Item}` |
| `retry <id> [--stage S]` | `failed`·`waiting_quota`·`needs_pdf` 단계를 `pending`으로(시도 횟수 0). `--stage` 없으면 막힌 첫 단계 | `{"item": Item}` |
| `remake <id> --from review\|script\|audio` | 지정한 단계부터 다시 만들도록 대기 상태로 돌림 | `{"item": Item}` |
| `remove <id> [--delete-files]` | 큐에서 뺌. 실행 중이면 거절(종료 코드 4). 파일은 기본 보존 | `{"removed": "<id>", "files_deleted": bool}` |

`target`으로 바꾼 목표는 다음 단계부터 적용돼요. 진행 중인 단계는 끝까지 마쳐요. `run --until`을 지정한 실행은 지정한 단계까지 진행해요.

#### remake

```sh
papercast-cli remake <id> --from review|script|audio \
  [--review-engine claude|codex] [--review-model NAME] \
  [--script-engine claude|codex] [--script-model NAME] [--as-new] [--json]
```

기본 동작은 지정한 단계와 이후 모든 단계의 실행 기록을 지우고 `pending`으로 돌려요. 각 단계의 시도 횟수는 0부터 시작해요. 현재 목표가 지정한 단계보다 앞에 있으면 목표를 지정한 단계로 올려요. 큐 순서와 우선순위는 그대로예요. 기존 `review.md`, `script.json`, `episode.m4a`는 새 결과로 덮어쓸 때까지 남아 있어요.

`--review-*`는 `--from review`에서, `--script-*`는 `--from review` 또는 `--from script`에서 쓸 수 있어요. 엔진을 생략하고 모델만 지정할 수 있어요. 모델 이름은 설정과 같은 규칙을 적용해요. 영문자나 숫자로 시작하며 최대 100자예요. 빈 문자열(`""`)은 엔진 CLI 기본 모델을 뜻해요. 테스트용 엔진으로 `fake`도 허용해요.

지정한 값은 `stages.<stage>.override`에 `{"engine": "codex", "model": null}` 형태로 기록해요. `null`은 해당 값을 생략했다는 뜻이에요. 엔진을 바꾸고 모델을 생략하면 새 엔진의 CLI 기본 모델을 써요. 새 엔진이 기존 폴백과 같으면 반대 엔진을 폴백으로 쓰고 폴백 모델은 그 엔진의 CLI 기본값으로 돌려요. 대본 override는 writer·editor에 모두 적용돼요. 단계를 실행하거나 `retry`해도 override는 남아요.

잘못된 옵션이나 가져온 단계(`imported: true`)가 재생성 범위에 있으면 종료 코드 2를 반환해요. 항목이 없으면 종료 코드 3을 반환해요. 제자리에서 다시 만들 때 실행 중인 단계가 있으면 종료 코드 4를 반환해요.

`--as-new`를 붙이면 같은 논문을 새 큐 항목으로 만들어요. ID는 원본 ID 끝의 `-v숫자`를 뗀 뒤, DB와 라이브러리에서 비어 있는 가장 작은 번호(2부터)를 붙여 정해요. 새 항목은 원본과 같은 우선순위의 맨 뒤에 들어가요. 논문 정보와 메모를 복사하고 재생 기록은 새로 시작해요. JSON 결과의 `{"item": Item}`은 새 항목을 담아요.

`--as-new`는 `--from review`와 `--from script`에서 쓸 수 있어요. 지정한 단계 앞의 모든 단계가 완료되어야 하며, 지정한 단계부터는 시도 횟수 0의 `pending`으로 시작해요. `paper.txt`는 필수이고, `paper.pdf`는 있으면 복사해요. 대본부터 다시 만들 때는 `review.md`도 필요해요. 원본의 이후 단계가 실행 중이어도 새 항목을 만들 수 있어요. 필수 파일이나 완료된 앞 단계가 없으면 종료 코드 2를 반환해요.

#### `edit`

```sh
papercast-cli edit <id> [--title T] [--authors "A; B; C"] [--year 2024] [--venue "ICML"] [--json]
```

옵션을 하나 이상 지정하면 해당 필드만 바꾸고 `{"item": Item}`을 돌려줘요. 저자 이름은 세미콜론으로 나누고 양쪽 공백과 빈 이름을 제거해요. `--authors ""`와 `--venue ""`로 각각 저자 목록과 학회·저널을 지울 수 있어요. 연도는 1000부터 2999까지의 정수만 허용하고, 제목이 비어 있거나 공백뿐이면 사용 오류(종료 코드 2)를 반환해요. 항목이 없으면 종료 코드 3을 반환해요.

#### `progress`

```sh
papercast-cli progress <id> --position SECONDS [--duration SECONDS] [--state in_progress|finished] [--updated-at ISO] [--json]
papercast-cli progress <id> --reset [--json]
```

재생 위치와 상태를 로컬에 저장하고 `{"item": Item, "applied": bool}`을 돌려줘요. 기본 상태는 `in_progress`예요. 위치는 0 이상의 유한한 숫자여야 해요. 길이를 지정하면 0보다 큰 유한한 숫자여야 하고 위치는 길이까지만 저장해요.

`--updated-at`은 시간대가 포함된 ISO 8601 시각을 받아 UTC로 저장해요. 생략하면 현재 시각을 기록해요. 저장된 시각이 더 최신이면 저장된 진행 상태를 돌려주고 `applied`는 `false`예요. 시각이 같으면 새 입력을 반영해요.

`--reset`은 재생 기록을 지워 `listening`을 `null`로 돌려요. 이미 기록이 없다면 `applied`는 `false`예요. 항목이 없으면 종료 코드 3, 옵션이 잘못되면 종료 코드 2를 반환해요.

#### `metadata`

```sh
papercast-cli metadata [<id>] [--json]
```

저자·연도·학회가 모두 비어 있는 arXiv·DOI 항목(또는 지정한 `<id>`)의 빈 칸을 arXiv·Semantic Scholar에서 받아 채워요. 이미 값이 있는 칸은 덮어쓰지 않고, 모르는 값은 비워 둬요(arXiv는 학회를 알 수 없어 `null`). 항목 사이에 3초씩 쉬어요. 결과는 `{"checked": N, "updated": N, "failed": N}`(`failed` = 네트워크 오류 등으로 조회 실패). 새 논문은 fetch 단계에서 같은 정보를 함께 채워요(PDF가 없어도).

### 4.5 `status`

```
papercast-cli status [--usage] [--json]
```

```json
{
  "v": 1, "ok": true,
  "data": {
    "home": "/Users/…/Papercast",
    "worker_version": "0.1.0",
    "running": {"run_id": "…", "pid": 4242, "trigger": "launchd", "started_at": "…", "item": "arxiv-…", "stage": "review"},
    "queue": {"queued": 2, "in_progress": 1, "ready": 5, "blocked": 1, "failed": 0},
    "last_run": {"run_id": "…", "finished_at": "…", "exit_code": 0, "trigger": "launchd"},
    "next_run_due_at": "2026-12-06T15:00:00Z",
    "engines": {
      "claude": {"installed": true, "path": "/opt/homebrew/bin/claude", "remaining": {"five_hour_pct": 93, "weekly_pct": 75}, "logged_in": true, "min_remaining_pct": 15, "available": true},
      "codex":  {"installed": true, "path": "…", "remaining": {"five_hour_pct": 87, "weekly_pct": 84}, "logged_in": true, "min_remaining_pct": 15, "available": true}
    },
    "warnings": ["ANTHROPIC_API_KEY is set in the environment"]
  }
}
```

- `running`은 잠금이 잡혀 있을 때만 객체, 아니면 `null`이에요.
- 기본 `status`는 실행 파일 경로만 확인해요. 엔진을 호출하지 않으며, `remaining`은 `null`이고 `available`은 설치 여부와 같아요.
- `--usage`를 붙이면 설치된 엔진의 사용량을 병렬로 조회해요. 인증 상태 확인이나 엔진 프로세스 실행이 필요해 응답이 늦어질 수 있어요. 위 예시는 `--usage` 출력이에요. `remaining.*`은 남은 양(100 − 사용률)이고, 읽지 못한 창은 `null`이에요. 사용량을 읽지 못한 엔진의 `remaining` 전체는 `null`이에요. 일반 텍스트 출력에는 엔진별 남은 양을 한 줄씩 표시해요.
- `logged_in`은 `--usage`를 붙였을 때만 채워요(엔진 자신의 로그인 명령 `claude auth status`·`codex login status`를 실행하므로 느려질 수 있어요). 값은 `true`·`false`, 설치 안 됐거나 명령이 실패해 알 수 없으면 `null`이고, 기본 `status`에서는 늘 `null`이에요. 데스크톱 앱은 `true`에서 `false`로 바뀔 때 '로그인 풀림' 알림을 보내요.
- `--usage`에서 `available`은 설치되어 있고, 엔진이 한도 도달을 보고하지 않았으며, 확인한 모든 창이 `[engine_limits]`의 해당 엔진 기준 이상일 때 `true`예요. 설치된 엔진의 사용량을 읽지 못해도 `available`은 `true`예요(4.7의 "사용량 모름").

### 4.6 `stop`

```
papercast-cli stop [--grace 10] [--json]
```

잠금 파일의 `pid`에 SIGTERM → 실행 중 단계는 `pending`으로 되돌아가고(실패로 안 셈) 작업 폴더가 지워져요([runner](runner.md) 1.1) → `--grace`초 안에 안 끝나면 SIGKILL. 출력: `{"stopped": true, "pid": 4242, "killed": false}`. 돌고 있는 게 없으면 `{"stopped": false}`와 종료 코드 0.

### 4.7 `tick`, `run`

```
papercast-cli tick [--max-items N] [--if-due] [--trigger NAME] [--events jsonl | --json]
papercast-cli run  --item <id> [--until fetch|review|script|audio] [--trigger NAME] [--events jsonl | --json]
```

- 같은 실행 엔진을 써요. `tick`은 큐 순서대로 최대 `items_per_tick`(기본 1)편을 고르고, `run`은 지정한 항목 하나를 골라요. 둘 다 저장된 목표 단계까지 이어서 실행해요. `run --until`을 지정하면 그 단계까지 실행하고, 저장된 목표는 그대로 유지해요.
- 시작할 때 `papercast.lock`을 비차단으로 잡고, 이미 있으면 바로 종료 코드 4(`busy`).
- 실행이 끝나면 설정과 계정 자격이 있는 경우 전체 큐의 완료 오디오를 업로드해요(4.14절). 업로드 오류는 실행 결과·종료 코드를 바꾸지 않아요. 업로드를 시도한 `--json` 결과에는 `data.sync`가 추가돼요.
- 실행할 항목을 고르기 전에 완료된 오디오의 누락된 줄별 재생 시각을 복구해요(4.11절).
- 순서(항목마다): **이미 `done`인 단계는 건너뛰고**(ADR 0011) `fetch → review → script → audio` 중 남은 것을 진행. 단계마다 시작 전에 엔진 선택·사용량 확인([engines](engines.md) 4~5절):
  1. 주 엔진 사용 가능(설치됨 + 남은 양 ≥ 기준) → 사용
  2. 아니면 폴백 엔진
  3. 둘 다 안 되면 그 단계는 `waiting_quota`, **이번 실행은 멈춤**(이벤트 `stopped`, 종료 코드 5). 그 엔진이 필요 없는 단계는 계속(예: Claude가 막혔어도 이미 리뷰가 있는 항목의 대본은 Codex로).
- 사용량을 못 읽으면 막지 않고 `warning: usage_unknown`.
- 단계 결과 검사 실패는 같은 엔진 1번 더 → 폴백 1번 → `failed`. 시간 초과·오류는 같은 엔진 최대 2번(백오프) → `failed`. (engines.md 5절 그대로)
- `--if-due`: 마지막 **시작** 시각에서 `tick_interval_hours`(기본 6)가 안 지났으면 아무것도 안 하고 종료 코드 0(`{"skipped": "not_due"}`). launchd가 자주 깨워도 간격을 지키게 하고, 잠자기로 놓친 실행은 깨어난 뒤 첫 호출에서 보충돼요(5절).
- `--if-due`로 건너뛸 때는 `--events jsonl`에서도 이벤트 없이 `{"v":1,"ok":true,"data":{"skipped":"not_due"}}` 한 줄만 내보내요(실행이 아니라서 `run_id`·`finished`가 없음).
- 종료 코드는 결과를 합쳐 정해요(2.1절): 사용량 멈춤 5, 실패한 단계가 있으면 6, `fetch`가 `needs_pdf`인 항목이 있으면 7 중 가장 큰 값. 사용자 중지(SIGTERM)는 항상 0.
- SIGTERM을 받으면 `stop`과 같게 정리하고 종료 코드 5가 아니라 **0**, 이벤트 `finished`의 `summary.stopped: "user"`. 핸들러는 플래그만 세우고, 엔진 자식(새 세션으로 뜸)은 `run_cli`가 폴링으로 플래그를 보고 프로세스 그룹째 죽여요. `fetch`·오디오 단계는 도는 중에는 플래그를 안 봐서 단계가 끝나야 멈춰요(`--grace` 뒤 SIGKILL).
- `--trigger`는 기록용(`launchd`·`app`·`agent`·`manual`, 기본 `manual`).
- `--json` 출력 `data`: `{"run_id": "…", "exit_code": 0, "summary": {…}, "items": [{"item": "…", "stages_done": ["fetch","review"], "status": "ready"}…], "stopped": null | {…}}`.

### 4.8 `service` (P2)

```
papercast-cli service install [--interval-hours 6] [--dry-run] [--json]
papercast-cli service uninstall [--dry-run] [--json]
papercast-cli service status [--json]
```

macOS LaunchAgent로 스케줄을 맡겨요(GUI가 없을 때의 기본, 5절). `--dry-run`은 만들 plist 내용과 실행할 명령만 출력하고 아무것도 등록하지 않아요. **실제 등록(`launchctl bootstrap`)은 사용자 승인 뒤에만** 해요(개발 중에는 쓰지 않음).

구현된 동작(pc-dc9.13):
- plist는 `~/Library/LaunchAgents/com.papercast.tick.plist`(환경변수 `PAPERCAST_LAUNCH_AGENTS`로 폴더를 바꿀 수 있어요, 테스트용). `StartInterval` 1800초 + `RunAtLoad`, 로그 `<home>/logs/launchd.log`. 환경변수는 설치할 때의 `PATH`만 넣고 `ANTHROPIC_API_KEY`는 넣지 않아요. 기본 홈이 아니면 `--home <home>`을 인자에 넣어요.
- 실행 파일은 `shutil.which("papercast-cli")`, 없으면 `sys.argv[0]`. 못 찾으면 종료 코드 1.
- `--interval-hours`는 plist에 들어가지 않아요(30분마다 깨우고 `--if-due`가 간격을 지킴). 값을 주면 "`config.toml`의 `tick_interval_hours`를 바꾸라"는 경고만 `warnings`에 담아요.
- `install`은 먼저 `launchctl bootout`(실패 무시)을 하고 `bootstrap`해서 몇 번을 불러도 같아요. `uninstall`은 `bootout` + plist 삭제이고 설치 전이어도 0. 명령은 `gui/<uid>` 도메인.
- `--dry-run --json` → `{"plist_path", "plist", "commands": [[...]]}`(uninstall은 `plist` 없음). `status --json` → `{"installed", "loaded", "plist_path"}`(`launchctl print` 종료 코드 0이면 loaded). `status`에 `--dry-run`은 사용법 오류(2).

### 4.9 `config get/set`

```
papercast-cli config get [key] [--json]
papercast-cli config set <key> <value> [--json]
```

- 점 표기 키로 설정을 읽고 써요(예: `items_per_tick`, `engines.review.engine`, `audio.backend`).
- `get`은 기본값·대본 단계 상속을 포함해 돌려줘요. 키를 주면 `{"key": "…", "value": …}`, 생략하면 `{"config": {"평평한 키": 값, …}}`.
- `set`은 대상 필드 타입에 맞게 정수 또는 문자열로 변환하고 `{"key": "…", "value": …, "previous": …}`를 돌려줘요. 임시 파일을 기존 로더로 검증한 뒤 원자적으로 교체해요. TOML 주석은 보존하지 않아요.
- Google 데스크톱 OAuth 설정을 `set`하면 응답의 `value`와 `previous`는 `null`이에요. 저장한 값은 `config get`으로 확인할 수 있어요.
- 알 수 없는 키, 잘못된 타입·목표·엔진·오디오 백엔드는 종료 코드 1(`error`). 실패하면 기존 파일은 바꾸지 않아요. 엔진 폴백은 빈 문자열로 끌 수 있어요.
- `engines.<stage>.model`과 `fallback_model`은 빈 문자열(CLI 기본 모델) 또는 영문자·숫자로 시작하는 1~100자 이름을 받아요. 나머지 문자에는 영문자·숫자와 `._:/[]-`를 쓸 수 있어요. TOML에서 잘못된 값은 경고를 남기고 기본값을 사용해요.

### 4.10 `prompt list/get/set/reset`

```sh
papercast-cli prompt list [--json]
papercast-cli prompt get <kind> [--json]
papercast-cli prompt set <kind> --file <path> [--json]
papercast-cli prompt set <kind> --stdin [--json]
papercast-cli prompt set <kind> - [--json]
papercast-cli prompt reset <kind> [--json]
```

- 모든 하위 명령에서 `--home`·`--json`을 쓸 수 있어요. 아래 출력은 JSON 봉투의 `data`예요.
- kind는 `review`, `review_rules`, `script_writer`, `script_editor` 순서로 고정이에요.
- `list` → `{"prompts":[{"kind":"review","overridden":false}, …]}`. 네 종류 모두 돌려줘요.
- `get` → `{"kind":"…","text":"현재 본문","default_text":"초기값 본문","overridden":false,"placeholders":["허용 이름", …]}`. `placeholders`는 이름순이에요.
- 수정본은 `<home>/prompts/<kind>.md`, 초기값은 `worker/prompts/<kind>.md`예요(wheel 설치본에는 `papercast/default_prompts/`로 같이 들어 있어요). 수정본이 있으면 우선 읽어요.
- `set`은 UTF-8 파일 또는 표준입력(`-`·`--stdin`·`--file -`) 중 하나에서 읽어요. 검증 후 같은 폴더의 임시 파일을 rename해서 원자적으로 저장하고, 폴더가 없으면 만들어요. 출력은 `{"kind":"…","overridden":true}`예요.
- 빈 본문(공백만 있는 본문 포함), 모르는 `{{placeholder}}`, 닫히지 않은 `{{`는 종료 코드 1(`error`)로 거절하며 기존 파일을 보존해요. 초기값이 비어 있어도 빈 본문을 저장할 수 없어요. 검증은 `render`와 같은 규칙을 써요.
- `reset`은 수정본만 지워요. 없어도 성공하며 `{"kind":"…","overridden":false}`를 돌려줘요.
- 알 수 없는 kind는 종료 코드 1(`error`), 메시지는 `unknown prompt kind: <kind>`예요. 필수 인수 누락·입력 방식 중복은 사용법 오류(2)예요.
- 텍스트 모드는 한 줄 요약이며, `get`만 현재 본문을 그대로 출력해요.

| kind | 허용 placeholder |
|---|---|
| `review` | `research_profile`, `paper_meta` |
| `review_rules` | `review_guide`, `paper_text`, `research_profile`, `paper_meta` |
| `script_writer` | `paper_text`, `review`, `research_profile`, `paper_meta` |
| `script_editor` | `paper_text`, `review`, `script_json`, `check_report`, `research_profile`, `paper_meta` |

`research_profile`·`paper_meta`는 모든 kind에서 선택값으로 허용해요. 이 명령은 placeholder 문법·허용 이름을 검증하며, 각 단계의 필수 placeholder 포함 여부는 기존 단계 실행 시 검사해요. `review` 지침 본문은 기존 방식대로 리뷰 규칙에 삽입돼요.

### 4.11 `timings`

```
papercast-cli timings [--json]
```

- 오디오 단계가 `done`이고 `episode.m4a`와 `script.json`이 있는 항목의 누락된 `timings.json`을 복구해요. 줄별 WAV가 모두 있는 캐시 중 수정 시각이 가장 최근인 폴더를 사용해요. 옛 파일의 `lines`에 `text`가 없으면 `script.json`과 줄 수가 같을 때 시각은 그대로 두고 `speaker`·`text`만 채워요. 이때 오디오 캐시는 필요하지 않아요. 이미 `text`가 있는 파일은 그대로 둬요. 줄 수가 다르거나 파일이 깨졌으면 수정하지 않고 건너뛰어요.
- 누락된 파일을 복구할 때 캐시를 사용할 수 없거나, 64 kbps 기준으로 파일 크기에서 추정한 재생 시간이 캐시로 계산한 재생 시간과 15% 넘게 차이 나면 해당 항목을 건너뛰어요.
- `--json` 출력 `data`의 `written`은 복구하거나 화자·본문을 채운 항목 수, `skipped`는 복구 대상 중 건너뛴 항목 수예요. 일꾼이 잠금을 사용 중이면 종료 코드 4(`busy`)로 끝나요.

### 4.12 `tts-sample`

```
papercast-cli tts-sample [--speed X] [--backend qwen3|supertonic|fake] [--json]
```

- 한국어 대사 두 줄을 로컬에서 합성해 `<home>/tmp/tts-sample.m4a`를 새로 쓰거나 덮어써요. 큐·DB·실행 잠금과 독립적으로 실행해요.
- 옵션을 생략하면 각각 `audio.speed`와 `audio.backend`를 사용해요. 1.0배 이외 속도에는 `ffmpeg`가 필요해요.
- `--json` 출력의 `data`에는 `path`(절대 경로), `duration_s`(초), `backend`, `speed`가 들어가요. 선택한 백엔드가 설치되어 있지 않으면 종료 코드 1(`error`)과 설치 방법을 반환해요.

### 4.13 `import`

```
papercast-cli import --title T [--audio F] [--review F] [--pdf F]
                     [--authors "A;B"] [--year N] [--venue V]
                     [--target review|script|audio] [--json]
```

- 오디오나 리뷰를 하나 이상 골라요. PDF만 큐에 넣으려면 `add`를 써요.
- 오디오(`.m4a`, `.mp3`, `.wav`)는 `episode.m4a`로 저장해요. `.mp3`와 `.wav`를 변환하려면 `afconvert` 또는 `ffmpeg`가 필요해요. 리뷰(`.md`, `.txt`)는 `review.md`로 복사해요.
- 오디오를 가져오면 목표가 `audio`인 완료 항목이 돼요. 대본과 자막은 생성하지 않아서 `files.script`와 `files.timings`는 `null`이에요. 리뷰도 고르면 함께 저장해요.
- 리뷰만 가져오면 기본 목표는 `review`예요. `--target script` 또는 `--target audio`를 지정하거나 나중에 `target <id> audio`를 실행하면 다음 실행 때 남은 단계가 이어져요.
- PDF를 고르면 `paper.pdf`로 복사하고 `paper.txt`를 추출해요. 추출에 실패하면 `warnings`에 사유를 담고, 대본은 리뷰만으로 만들 수 있어요.
- 제목은 양끝 공백을 정리하고, 저자·연도·학회는 `edit`과 같은 규칙을 써요. 정리한 제목의 UTF-8 바이트와 `audio`, `review`, `pdf` 순서의 입력 파일 바이트로 ID를 만들어요.
- JSON 출력의 `data`는 `{"item": Item, "created": true, "warnings": []}`예요. 같은 ID가 있으면 기존 항목을 돌려주며 `created`는 `false`예요.

### 4.14 `sync`

```
papercast-cli sync [id …] [--json]
```

- 지정한 항목만 업로드하고, ID를 생략하면 전체 큐를 확인해요. 오디오가 아직 완료되지 않았거나 변경이 없는 항목은 건너뛰어요.
- `sync.api_base_url`과 연결된 Mac의 계정 자격이 필요해요. 없으면 종료 코드 1(`error`), 없는 ID는 3(`not_found`), 다른 실행이 잠금을 잡고 있으면 4(`busy`)예요.
- JSON 출력의 `data`는 `{"uploaded": ["id"], "skipped": [], "failed": [{"id": "…", "error": "…"}], "offline": false, "stopped": null}` 형태예요.
- 오프라인은 조용히 종료 코드 0과 `offline: true`를 돌려줘요. 일부 항목이 실패하면 6(`partial`), 서버·인증 오류로 업로드가 중단되면 1(`error`)과 `Upload stopped: <code>`를 돌려줘요. 중단 결과에도 `data`가 포함돼요.
- 업로드 상태는 항목의 `sync` 필드로 확인해요. 다음 `sync` 또는 `tick`·`run`에서 다시 시도할 수 있어요.

### 4.15 `phone`

```sh
papercast-cli phone connect [--name NAME] [--json]
papercast-cli phone cancel [--json]
papercast-cli phone status [--json]
papercast-cli phone disconnect [--json]
```

- `connect`는 시스템 브라우저에서 Google 로그인을 열고, 같은 Mac의 루프백 주소에서 최대 5분 동안 콜백을 기다려요. 로그인하면 Mac을 일꾼 기기로 등록하고 기기 자격을 키체인에 저장해요. `data`는 `{"connected": true, "device_id": "…"}`예요. 기본 이름은 `.local`을 뺀 호스트 이름이며, 비어 있으면 `Mac`을 써요. 이름은 최대 80자예요. 다시 연결할 때마다 새 기기를 등록하고 키체인 값을 덮어써요.
- 새 `connect`는 같은 데이터 폴더에서 이전 연결 시도를 정리한 뒤 브라우저를 열어요. `cancel`로 연결을 취소하면 대기 중인 `connect`는 `login_cancelled`로 끝나요. `cancel`은 종료를 확인하면 `data`에 `{"cancelled": true}`를, 실행 중인 연결이 없으면 `{"cancelled": false}`를 반환해요.
- `status`의 `data`는 `{"api_base_url_set": true, "client_id_set": true, "client_secret_set": true, "connected": true, "source": "keychain", "device_id": "…"}` 형태예요. `PAPERCAST_DEVICE_ID`와 `PAPERCAST_DEVICE_SECRET`을 모두 설정하면 환경 변수 자격을 먼저 읽고 `source`가 `"env"`예요. 자격이 없으면 `connected`는 `false`이고 `source`와 `device_id`는 `null`이에요. `connected`는 로컬 자격이 있는지를 보여줘요.
- `disconnect`는 Mac의 키체인 항목을 지워요. 이미 항목이 없어도 성공이며, 서버의 기기 등록과 환경 변수 자격은 유지돼요. `data`는 `{"disconnected": true, "server_device_kept": true}`예요.
- 실패 시 종료 코드는 `1`이고, JSON의 `error.code`는 `error`예요. `error.message`에 아래 코드가 들어가요.

| 상황 | `error.message` |
|---|---|
| 설정 파일 오류 | `invalid_config` |
| 연결 설정 누락 | `missing_api_base_url`, `missing_client_id`, `missing_client_secret` |
| 브라우저 또는 루프백 열기 실패 | `browser_unavailable`, `loopback_unavailable` |
| 로그인 취소 또는 콜백 시간 초과 | `login_cancelled`, `login_timeout` |
| 연결 프로세스를 정리하거나 추적할 수 없음 | `cancel_failed` |
| Google 토큰 교환 실패 또는 로그인 거부 | `google_exchange_failed`, `google_rejected` |
| 초대받지 않은 계정 | `not_invited` |
| 백엔드 연결 실패, 요청 실패 또는 잘못된 응답 | `offline`, `server_error`, `invalid_response` |
| 키체인 저장 또는 삭제 실패 | `keychain_write_failed`, `keychain_delete_failed` |

### 4.16 `engines`

```sh
papercast-cli engines [--json]
```

```json
{
  "v": 1, "ok": true,
  "data": {
    "engines": {
      "claude": {"installed": true, "default_model": "claude-sonnet-5-5", "default_source": "observed", "models": ["opus", "sonnet", "haiku"], "model_prefixes": ["claude-"]},
      "codex": {"installed": true, "default_model": "gpt-6.2-sol", "default_source": "catalog", "models": ["gpt-6.2-sol"], "model_prefixes": []}
    }
  }
}
```

- 기본 모델은 모델을 지정하지 않은 성공한 실행에서 관찰해 `observed_models.json`에 저장해요(`observed`). 사용자 CLI 설정 파일의 모델 설정은 일꾼 실행에 적용되지 않아요.
- 관찰값이 없으면 Codex는 공개 모델 목록의 첫 항목을 추정값으로 표시해요(`catalog`). 확인할 값이 없으면 `default_model`과 `default_source`는 `null`이에요.
- Codex 목록은 로컬 `codex debug models`에서 읽어요. 미설치, 명령 실패 또는 10초 시간 초과 시 빈 목록이에요. Claude는 별칭과 전체 모델명 접두사를 제공해요.

## 5. 6시간 스케줄 (GUI 없을 때)

- LaunchAgent `com.papercast.tick`(제안): 자주(예: **30분마다** + 로그인 때) `papercast-cli tick --if-due --trigger launchd --events jsonl`을 불러요. 로그는 `<home>/logs/launchd.log`.
- 이유: launchd의 `StartInterval`은 Mac이 잠든 시간을 세지 않아서 6시간 간격 하나로는 놓치기 쉬워요. 자주 깨우고 **`--if-due`가 6시간을 지키게** 하면 잠자기 뒤 첫 호출에서 놓친 실행이 보충돼요([runner](runner.md) 2절).
- 겹침 방지는 파일 잠금 하나. 데스크톱 앱이 스케줄을 맡게 되면 앱이 같은 CLI를 같은 잠금으로 불러서, **launchd는 `service uninstall`로 끄는** 구조예요([ADR 0009](../adr/0009-desktop-app-runs-worker.md)). 둘 다 켜져 있어도 잠금 때문에 한 번에 하나만 돌아요.

## 6. 설정 `config.toml` (제안)

```toml
default_target = "review"        # add에서 --target 생략 시
items_per_tick = 1
tick_interval_hours = 6

[engines.review]        # 단계: review, script_writer, script_editor
engine = "claude"       # claude | codex | fake(테스트용)
model = ""              # 빈 값이면 CLI 기본 모델
fallback = "codex"
fallback_model = ""     # 폴백 엔진에 줄 모델, ""이면 그 CLI 기본

[engines.script_writer]
engine = "codex"
fallback = "claude"
# script_editor는 생략하면 script_writer와 같게

[engine_limits]         # 남은 양 기준(%): 아래로 떨어지면 그 엔진으로 논문을 안 돌림
claude_min_remaining_pct = 15
codex_min_remaining_pct = 15

[audio]
backend = "qwen3"       # qwen3 | supertonic | fake(테스트용)
speed = 1.0

[ui]
palette = "ink"        # ink | metro | celadon
mode = "system"        # light | dark | system
auto_run = "false"     # true | false (앱이 켜져 있는 동안 주기 실행)
subtitle_style = "list"  # list | chat

[sync]
api_base_url = ""  # https://… 비우면 업로드 안 함
# Google Cloud의 데스크톱 앱 OAuth 클라이언트. 시크릿은 데스크톱 앱에서 비밀이 아니지만 저장소에 올리지 않음.
google_desktop_client_id = ""
google_desktop_client_secret = ""
```

- 위 키는 `config get/set`으로 읽고 쓸 수 있어요.

| 오디오 설정 키 | 기본값 | 허용값 |
|---|---|---|
| `audio.backend` | `qwen3` | `qwen3`, `supertonic`, `fake`(테스트용) |
| `audio.speed` | `1.0` | 0.8~1.5배 |

- `ui`는 데스크톱 앱 설정이에요(외관, 주기 실행 켜짐, 대본 보기). 워커는 쓰지 않고 앱이 `config get/set`으로 읽고 써요.
- `sync.api_base_url`은 에피소드를 올릴 백엔드 주소예요. HTTPS를 쓰고, 로컬 테스트에서는 `http://127.0.0.1`과 `http://localhost`도 쓸 수 있어요.
- `sync.google_desktop_client_id`와 `sync.google_desktop_client_secret`은 `phone connect`에 필요해요. 값은 빈 문자열이거나 공백·제어 문자가 없는 256자 이하의 문자열이에요.
- 한도 기본값은 사용자 규칙 "남은 사용량 15% 아래면 멈춤"(5시간·주간 어느 창이든)에 맞춰요([engines](engines.md) 2절의 20/10은 제안값이었음).
- 설정 파일이 없어도 위 기본값으로 돌아요. 알 수 없는 키는 경고만.

## 7. 구현 구조 (`worker/`)

```
worker/
├── pyproject.toml           이름 papercast, 스크립트 papercast-cli = papercast.cli:main, 개발 의존성 ruff·pytest
│                            (TTS 의존성은 extra `tts`, `supertonic`으로 분리)
├── prompts/                 review.md, review_rules.md, script_writer.md, … (처음 값·비상용)
├── src/papercast/
│   ├── cli.py               argparse, 출력(JSON/글), 종료 코드, 서브명령 등록
│   ├── paths.py config.py db.py lock.py events.py runlog.py
│   ├── queue.py resolver.py fetcher.py
│   ├── engines/             base(어댑터 규약), claude, codex, fake, usage, select(폴백)
│   ├── stages/              review.py script.py audio.py
│   ├── tick.py              tick/run/stop
│   └── service.py           launchd (P2)
└── tests/                   가짜 엔진·가짜 TTS, 임시 home
```

- 기본 테스트는 `engine = "fake"`, `audio.backend = "fake"` 등을 사용해요. `uv run ruff check . && uv run pytest`가 완료 조건이에요. 실제 Supertonic 합성 테스트는 패키지를 설치한 뒤 `PAPERCAST_TTS_SMOKE=1`을 설정하면 실행해요. [작업 지침](../../AGENTS.md) · [TTS 설치](../ops/deploy.md#tts-설치)
- `poc/`는 읽기만 하고, 대본·TTS 코드는 `worker/`로 **가져와** 정리해요(POC팀 폴더는 안 건드림).

## 실행 로그 (`<home>/logs/papercast.jsonl`)

`tick`·`run`은 `--events` 여부와 상관없이 **같은 자리(`<home>/logs/papercast.jsonl`)에 한 줄에 JSON 하나씩** 남겨요. 파일 권한은 600, 10 MiB를 넘으면 다음 실행 때 `papercast.jsonl.1`로 한 번 넘기고 새로 시작해요(옛 파일은 하나만 보관).
- 모든 줄에 `ts`, `run_id`, `event`가 있어요. `run_id`로 한 실행을 묶어 봐요.
- 3절의 이벤트(`started`·`item`·`stage`·`warning`·`stopped`·`finished`)가 그대로 들어가요.
- 엔진 호출마다 `engine` 줄: `item`, `stage`, `attempt`, `engine`, `model`, `model_used`, `fallback_used`, `kind`, `exit_code`, `elapsed_s`, `error`(고정 문구), **실패하면 `stderr_tail`**(엔진 stderr 끝 2000자). 에러 원인(예: 샌드박스 오류, 로그인 만료)은 여기서 봐요.
- 형식 검사에 걸린 출력은 `validation` 줄(`error`는 `check_failed:코드,…`, 글자 수만 있고 본문은 없음).
- 실패·대기로 끝난 단계는 `stage_failed`/`stage_blocked` 줄(`item`, `stage`, `state`, `error`). 오디오·러너의 예외는 `exception` 줄에 traceback 끝 4000자.
- **남기지 않는 것**: 프롬프트, 논문 본문, 리뷰·대본 본문, 토큰·키. `stderr_tail`에서는 프롬프트 그대로 에코된 부분을 `[prompt omitted]`로, 토큰처럼 보이는 문자열을 `[redacted]`로 바꿔요(완벽한 검열은 아니라서 로그 파일을 남에게 보내기 전에는 훑어봐요).
- 로그를 쓰다 실패해도(디스크 등) 실행은 멈추지 않아요.
