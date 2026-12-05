# 프롬프트 저장과 버전 관리

사용자 요청(2026-12-06): **대본을 만드는 프롬프트를 백엔드에 저장해 두고 나중에 고칠 수 있게.** 같은 성격의 프롬프트도 모두 같은 방식으로 다뤄요. 결정 기록은 [ADR 0007](../adr/0007-prompts-in-backend.md).

## 1. 다루는 프롬프트

| 종류 (`kind`) | 쓰는 곳 | 쓰는 모델 |
|---|---|---|
| `review` | 논문 리뷰 마크다운 ([review-and-podcast](review-and-podcast.md)) | Claude |
| `rank` | 추천 후보 랭킹 ([paper-discovery](../research/paper-discovery.md)) | Claude |
| `script_writer` | 대본 작가 ([audio-script-tts](../research/audio-script-tts.md)) | Codex (막히면 Claude) |
| `script_editor` | 대본 편집 패스 | Codex (막히면 Claude) |
| `podcast` | NotebookLM 오디오 생성 지시문 | NotebookLM |

프롬프트는 **틀(템플릿)** 이에요. `{{paper_text}}`, `{{review}}`, `{{target_minutes}}`, `{{research_profile}}` 같은 자리만 있고, 실제 값은 Mac 일꾼이 실행 때 채워요. 그래서 **개인 연구 노트는 클라우드에 올라가지 않아요.**
종류마다 꼭 있어야 하는 자리 목록이 있고, 저장할 때 백엔드가 빠진 자리를 검사해 거절해요(예: `script_writer`는 `{{paper_text}}`, `{{review}}` 필수).

## 2. 버전

- 고칠 때마다 **새 버전**이 생겨요(1, 2, 3 …). 옛 버전은 지우지 않아요.
- 종류마다 **현재 버전(active)** 포인터가 하나 있어요. 새 버전을 저장하면 기본으로 현재 버전이 돼요("저장만 하고 아직 안 쓰기"도 가능).
- **되돌리기** = 현재 버전 포인터를 옛 버전으로 옮기기. 새 버전을 만들지 않아서 기록이 그대로 남아요.
- 동시에 두 곳에서 고치면: 저장 요청에 `base_version`을 넣고, 그 사이 현재 버전이 바뀌었으면 409로 거절 → 화면에서 다시 불러와 합치기.
- **지정 버전(pin)**: 설정에서 종류별로 "항상 버전 N" 고정 가능. 큐 항목 하나에만 다른 버전을 쓰게 할 수도 있어요(아래 "다시 만들기").

## 3. 에피소드마다 기록

에피소드(와 Job)에 **어떤 버전으로 만들었는지** 남겨요.

```json
"made_with": {
  "prompts": {"review": 3, "script_writer": 7, "script_editor": 2},
  "models": {"review": "claude-opus-5-5", "script": "codex"},
  "audio": {"backend": "script_tts", "engine": "qwen3-tts", "voices": {"A": "jiyun-v2", "B": "dohyun-v1"}}
}
```

- 버전은 **일꾼이 작업을 가져갈 때(claim) 정해져요.** 작업 도중 프롬프트를 바꿔도 그 작업은 처음 버전으로 끝나요.
- 이걸로 "버전 7로 만든 에피소드들의 👍 비율"을 볼 수 있어요.
- **다시 만들기**(제안): 데스크톱에서 에피소드를 골라 "다른 프롬프트 버전으로 다시 만들기" → `prompt_overrides`가 붙은 큐 항목으로 들어가요. 같은 논문으로 두 버전을 나란히 들어 볼 때 써요.

## 4. Mac 일꾼이 받아 쓰는 법

1. tick 시작 때 `GET /worker/prompts` → 종류별 쓸 버전(현재 버전 또는 지정 버전)과 본문, `sha256`.
2. 받은 것을 로컬 캐시에 저장: `data/prompts/<kind>/<version>.md` + `data/prompts/active.json`.
3. **오프라인이거나 API가 실패하면** 캐시의 `active.json`을 그대로 써요. 하트비트에 "캐시 프롬프트 사용 중"을 표시해요.
4. 캐시도 없으면(처음 설치) 저장소에 같이 들어 있는 **기본 프롬프트 파일**(`worker/prompts/`, 처음 내용은 POC팀의 `poc/prompts/`에서 가져옴)을 써요.
5. 프롬프트 파일을 로컬에서 고쳐 올리는 CLI(제안): `papercast prompts pull`, `papercast prompts push <kind> <file> --note "…"`.

## 5. 고치는 화면

- **데스크톱 앱**: "프롬프트" 탭 — 종류 목록 → 편집기(고정폭 여러 줄 입력), 저장할 때 메모 한 줄, 버전 기록(날짜·메모·이 버전으로 만든 에피소드 수·👍 비율), 두 버전 비교(줄 단위 차이), "이 버전으로 되돌리기", 지정 버전 설정. 자세히는 [desktop-app](desktop-app.md).
- **iPhone 앱(나중)**: 보기 + 되돌리기만. 긴 프롬프트를 휴대폰에서 고치기는 불편해서 편집은 데스크톱에서. [mobile-app](mobile-app.md).

## 6. 저장 위치

[data-model](data-model.md)의 `Prompt` 항목, API는 [api](api.md)의 "프롬프트" 절.
본문은 DynamoDB 항목에 그대로 넣어요(항목 한도 400KB). 좋은 대본 예시(few-shot)를 많이 넣어 한도에 가까워지면 본문만 S3(`prompts/<kind>/<version>.md`)로 옮겨요.
