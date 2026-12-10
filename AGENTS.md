# Papercast — 에이전트 지침

Claude Code와 Codex가 함께 읽는 **단 하나의 지침 파일**이에요. `CLAUDE.md`는 이 파일을 불러오기만 해요. 규칙을 바꿀 때는 여기만 고쳐요.

## 프로젝트 요약

논문을 큐에 쌓아 두면 내 Mac이 주기적으로 **PDF 받기 → 한국어 리뷰 → 팟캐스트 오디오(대본 + 로컬 TTS, NotebookLM·Gemini는 쓰지 않음) → 휴대폰에서 듣기**까지 해 주는 도구. 지금은 사용자 1명이지만 여러 사용자에게 나눠 줄 수 있는 구조로 설계해요([overview](docs/architecture/overview.md)).
- 단계마다 Claude 또는 Codex를 골라요([engines](docs/architecture/engines.md)). 실행 주체는 데스크톱 앱([runner](docs/architecture/runner.md)). 보안 규칙은 [security](docs/architecture/security.md).
- 무거운 일(Claude·Codex·TTS)은 **Mac 일꾼에서만**. 클라우드(AWS 서버리스)는 저장·조회·감시만 하고 **LLM을 부르지 않아요.**
- 클라우드가 2시간마다 일꾼이 살아 있는지 확인하고, 늦으면 휴대폰(ntfy)에 알려요.
- 문서 색인: [README.md](README.md). 결정: [docs/adr/](docs/adr/README.md), [docs/product/decisions.md](docs/product/decisions.md).

## 저장소 구조

```
AGENTS.md / CLAUDE.md   에이전트 지침 (CLAUDE.md = @AGENTS.md)
README.md               문서 색인
docs/product/           PRD, 로드맵·리스크·열린 질문, 결정 기록
docs/architecture/      전체 구조, 보안, 실행 주체, 엔진, 일꾼, 백엔드, API, 데이터 모델, 데스크톱 앱, iPhone 앱, 프롬프트, 전달
docs/design/            화면 설계: 정보 구조, 흐름, 화면 목록 (Figma 안 씀 → HTML 프로토타입 → GPUI)
docs/research/          대본+TTS, 논문 탐색 조사 (NotebookLM 조사는 참고용 보관)
docs/ops/               스케줄링, 워치독, 배포
docs/adr/               결정 하나에 파일 하나 (NNNN-제목.md)
docs/dev/               개발 도구 추천
poc/                    오디오 POC (POC팀 담당, 다른 팀은 건드리지 않음)
worker/                 Mac 일꾼 — Python 3.12 + uv (큐·CLI·엔진 어댑터·fetch·리뷰·오디오 구현 중, 계약은 docs/architecture/cli.md)
backend/                듣기 전용 v0 API — Python 3.12 Lambda + uv, 인프라는 vibe-infra(Terraform)
desktop/                PC 앱 — Rust + GPUI (`desktop/scripts/bundle-app.sh`로 .app 설치, 개발 실행은 `Papercast-dev` 데이터 사용 — docs/ops/deploy.md)
mobile/   (예정)        iPhone 앱 — Flutter (iOS만, ~/IdeaProjects/yometeku 구조)
```

## 구성요소별 언어와 명령

코드가 생기면 각 폴더의 실제 명령으로 이 표를 고쳐요.

| 구성요소 | 언어 | 확인 명령 (완료 조건) |
|---|---|---|
| worker, poc | Python 3.12 + uv | `uv run ruff check . && uv run pytest` |
| backend | Python 3.12 (Lambda) + uv | `cd backend && uv run ruff check . && uv run pytest` |
| desktop | Rust + GPUI (Zed git 의존성, 커밋 고정) | `cargo fmt --check && cargo clippy -- -D warnings && cargo test` |
| mobile | Flutter / Dart | `flutter analyze && flutter test` |
| docs | 마크다운 (한국어) | 상대 링크가 깨지지 않았는지 확인 |

## 작업 규칙

- **사용자에게 하는 답변은 반드시 한국어**로 해요(Claude·Codex 모두, 보고·요약·질문 카드 포함). 사용자용 문서도 한국어. 코드·식별자·커밋 메시지는 영어(2026-12-06 사용자 요청).
- **커밋 메시지**: `- <keyword>: <message>` (예: `- feat: add queue claim endpoint`, `- docs: ...`). 키워드는 `feat`, `bug`, `refactor`, `chore`, `docs`, `test` 등.
  - 메시지는 반드시 `- `(하이픈+공백)으로 시작하고, 그 뒤에 키워드와 콜론. 제목은 영어로 짧게, 필요하면 본문을 빈 줄 뒤에.
  - 관련 Beads 이슈가 있으면 제목 끝에 붙여요: `- feat: add expander pass (pc-jcl.1)`.
  - 한 커밋에는 한 가지 목적만. 여러 기능을 한 번에 커밋하지 않아요.
- 커밋 끝의 `Co-Authored-By` 줄은 넣어도 돼요(예: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`). 안 넣어도 돼요.
- **PR 설명에는 "Generated with Claude Code" 같은 AI 표시 줄을 넣지 않아요.**
- **브랜치 전략(2026-12-06 확정)**: `main` + 이슈별 브랜치. 이슈마다 `pc-<id>` 브랜치(예: `pc-x9b.3`)를 워크트리로 만들고, `main`에는 리드가 검토 후 `--no-ff`로 병합해요. 분야별 통합 브랜치는 두지 않아요.
- 강제 push 금지. 원격은 `origin` = https://github.com/BranKein/papercast.git (2026-12-06 사용자가 만듦). **push는 매니저가 `main`에 병합할 때마다 바로 해요**(사용자 결정 2026-12-06, "그때그때 푸시"). 리드·서브세션은 push하지 않아요. `vibe-coding-playground`에는 서브모듈 `projects/papercast`로 등록돼요.
- **NotebookLM·Gemini는 쓰지 않아요**(2026-12-06 사용자 결정). 코드·화면·설정·새 문서에 선택지로 넣지 않아요. 오디오는 대본 + 로컬 TTS(Qwen3)만.
- 필요한 만큼만 코드를 써요(ponytail 플러그인: Claude는 이 프로젝트에만, Codex는 전역 설치, 2026-12-06. Codex에서 `/hooks` 승인 필요). 새 의존성은 꼭 필요할 때만.
- 프롬프트(리뷰·랭킹·대본 지시문)의 원본은 **백엔드**예요. 저장소의 `worker/prompts/`는 처음 값·비상용 기본값이에요([docs/architecture/prompts.md](docs/architecture/prompts.md)).
- `ANTHROPIC_API_KEY`를 실행 환경에 두지 않아요(Claude Code가 API 과금으로 바뀜).

## 결정은 바로 파일에 (2026-12-06 사용자 요청)

나중에도 기억해야 하는 결정(도구 도입, 언어·설계 선택, 작업 규칙)은 **정해진 그 자리에서 바로** `docs/product/decisions.md`에 날짜와 함께 적고, 에이전트 작업 방식이 바뀌면 이 AGENTS.md도 같이 고쳐요. 대화에만 남기지 않아요 — 세션은 지워지고 Codex는 커밋된 파일만 봐요.

## 이슈 관리 (Beads)

이슈는 Linear가 아니라 **Beads(`bd`)** 로 관리해요(앞이름 `pc`, 데이터는 저장소의 `.beads/`). 이 프로젝트에서 Linear는 쓰지 않아요.
- 할 일 찾기 `bd ready`, 보기 `bd show <id>`, 시작 `bd update <id> --status in_progress`, 끝나면 `bd close <id>`. 전체 `bd list`, 터미널 화면 `bv`.
- 하위 세션 이름·브랜치는 이슈 ID로 시작해요(예: 세션 `pc-x9b.2 화면 설계`). 커밋 메시지에 이슈 ID를 넣어도 돼요(예: `- docs: screen states (pc-x9b.2)`).
- 사용자 결정은 `bd create … -t decision -l user`로 남기고 `decisions.md`에도 한 줄.
- 일하다 새로 발견한 일은 `bd create … --deps discovered-from:<지금 이슈 id>`로 등록해요.
- 워크트리에서도 `bd`가 상위 폴더를 찾아 같은 데이터를 써요.

## 문서 갱신 규칙

- 설계가 바뀌면 같은 커밋에서 관련 문서(`docs/architecture/…`)도 고쳐요.
- 사용자가 새로 정한 것 → `docs/product/decisions.md`에 한 줄. 구조를 바꾸는 결정이면 `docs/adr/NNNN-제목.md`를 새로 쓰고 `docs/adr/README.md` 표에 추가. 옛 ADR은 고치지 말고 상태를 "대체됨"으로.
- 열린 질문이 풀리면 `docs/product/roadmap.md` 3절에서 지우거나 취소선 + 결과.
- 문서를 옮기거나 이름을 바꾸면 상대 링크와 `README.md` 색인을 같이 고쳐요.
- 기획·명세 변경은 기획팀을 거쳐요.

## 화면 디자인 (Impeccable, 2026-12-06)

화면(HTML 프로토타입, 관리 웹, 데스크톱 GPUI, Flutter 앱)을 만들거나 고칠 때는 **Impeccable** 디자인 스킬을 써요. AI풍 디자인(보라 그라데이션, 유리 카드, 판에 박힌 배치, 기본 글꼴)을 피하는 게 목적이에요.
- 설치 위치: Claude Code는 `.claude/skills/impeccable`, Codex는 `.agents/skills/impeccable`(둘 다 커밋됨). Claude는 `/impeccable …`, Codex는 `$impeccable …`.
- 디자인 맥락은 `/impeccable init`(Codex는 `$impeccable init`)이 만드는 `PRODUCT.md`에 둬요. 화면 작업 전에 먼저 읽어요. Flutter·iOS 화면은 `PRODUCT.md`의 `## Platform`을 맞춰요.
- 편집 후 자동 디자인 검사 훅: Codex는 `.codex/hooks.json`(커밋됨, Codex에서 `/hooks`로 한 번 승인 필요), Claude는 `.claude/settings.local.json`(커밋 안 됨, 이 Mac에만). 훅은 HTML·CSS에만 동작해요.
- 텔레메트리는 꺼 둠(`~/.impeccable/config.json`). 켜면 새 디자인 때 카탈로그 방향을 받아 와요.

## Team Harness

여러 세션으로 일할 때는 사용자 전역 지침(`~/.claude/CLAUDE.md`)의 **Team Harness** 절을 따라요.
- 매니저 1명 + 분야별 리드(기획·디자인·개발·검증 등, 필요할 때만 만듦) + 이슈별 워크트리 서브세션.
- 리드는 Claude, 구현은 기본으로 Codex. **Codex에게 맡길 수 있는 일(구현, 프로토타입, 대본 생성, 리뷰·검증 라운드)은 Codex에게 맡겨요**(사용자 요청 2026-12-06). Claude 세션은 앱 도구가 필요한 일(세션 관리, 브라우저, 시뮬레이터, Figma 등)이나 Codex가 실패한 일만. Codex 브리프에는 7항목(이슈·목표, 파일 경로, 따를 패턴 file:line, 건드리면 안 되는 것, 완료 명령, 커밋 규칙, 막히면 멈추고 보고)을 꼭 넣어요.
- **Codex에게 일을 맡길 때는 Codex CLI 백그라운드(`/codex:rescue --background`, `codex:codex-rescue` 에이전트)를 쓰지 않고, T3 Code 서브스레드로 만들어요**(사용자 결정 2026-12-06). `delegate_task`에 `target: {providerInstanceId: "codex", model: "gpt-6.1-sol" 또는 "gpt-6.2-sol", reasoningEffort: ...}(간단한 작업 = gpt-6.1-sol + low~medium, 복잡·위험한 작업 = gpt-6.2-sol + medium~high, 사용자 결정 2026-12-06)`, `role: "implementation"`(리뷰는 `review`), `mode: "async"`, 작업 설명(`task`)에 7항목 브리프를 통째로 넣어요(서브스레드는 부모 대화를 못 봐요). 리드 세션은 처음 한 번 `orchestrator_capabilities`를 불러 모델 이름을 확인해요(바뀔 수 있음). 같은 워크트리에서 순서대로 할 작업은 `isolation: "shared"`, 따로 체크아웃이 필요하면 `"worktree"`. 끝나면 알림이 오니 `task_status`로 결과를 읽고, 폴링하지 않아요. 이유: 스레드로 보여서 사용자가 진행을 보고 개입할 수 있어요.
- Codex 브리프의 완료 조건에는 **"GUI를 띄워 확인했으면 보고 전에 그 프로세스를 종료하고 임시 폴더를 지운다(`pgrep -fl Papercast` 결과 없음)"**를 꼭 넣어요(2026-12-07: 남은 QA 앱이 가짜 CLI로 떠 있어 사용자가 오류로 착각함).
- **워크트리를 만들면 `.claude/settings.local.json`을 메인 폴더(`~/papercast`)에서 복사해요**(커밋 안 되는 파일이라 워크트리에는 없음). 안 하면 그 세션에는 ponytail 플러그인과 Impeccable 검사 훅이 안 켜져요(2026-12-06 확인). `bd`는 워크트리에서도 같은 데이터를 써서 따로 할 일이 없어요.
- 리드는 자기 워크트리에 `TEAM_STATUS.md`(커밋하지 않음)를 두고, 매니저는 `MANAGER_NOTES.md`(커밋하지 않음)를 둬요.
- 사용자 결정이 필요하면 바로 질문 카드로, 한 카드에 한 질문, 내용을 말로 설명해요.

## 사용량 한도

- 큰 단계 전에 확인: Claude `node ~/.claude/scripts/claude-usage.mjs --json`, Codex `node ~/.claude/scripts/codex-usage.mjs --json`.
- 일 배분과 한도별 대응(Claude 높음 → 리뷰도 Codex로, Codex 높음 → Claude 서브세션, 둘 다 높음 → 커밋·노트 갱신 후 멈춤)은 Team Harness 절을 따라요.
- **남은 사용량이 15% 아래로 떨어지면(5시간·주간 어느 창이든, Claude·Codex 각각) 그쪽 작업을 멈추고, 초기화 시각 직후에 이어서 하도록 예약해요**(사용자 결정 2026-12-06). 멈추기 전에 커밋하고 `TEAM_STATUS.md`에 어디까지 했는지 적어요. 예약은 `schedule_task`(`type: "once"`, `runAt` = 사용량 스크립트가 알려 주는 초기화 시각 + 몇 분, 자기 스레드에 묶기)로 걸고 프롬프트에 "TEAM_STATUS.md 읽고 이어서 해"를 넣어요. 한쪽만 낮으면 다른 쪽으로 넘기고, 둘 다 낮으면 둘 다 멈추고 더 늦은 초기화 시각에 예약해요. 멈추고 예약한 사실은 매니저에게 알려요(`t3_thread_send`). 예약 시각에 Mac과 T3 앱이 켜져 있어야 해요.
- 이 프로젝트의 Claude 주간 상한은 **80%**(2026-12-06 확정). 닿으면 커밋하고 남은 일은 Codex로 넘겨요.

## 하지 말 것

- 다른 팀·세션이 맡은 폴더를 고치기 (특히 `poc/`는 POC팀만).
- 같은 파일을 두 세션이 동시에 고치기.
- 클라우드 코드에서 LLM(Claude·Codex·Gemini 등) 부르기.
- 원격 저장소 만들기, 매니저 말고 push(강제 push 금지), 배포, AWS 리소스 직접 변경(변경은 vibe-infra Terraform으로), 계정·결제·비밀 키 입력 — 사용자 몫.
- 비밀 값(토큰, ntfy 토픽, Google 클라이언트 비밀, 쿠키) 커밋. `.gitignore`의 `library/`, `*.pdf`, `poc/inputs/`, `poc/out/`를 지켜요.
- 연구 노트(`research/`)를 클라우드에 올리기.
- 사용자가 안 정한 것을 정한 것처럼 문서에 쓰기 — "제안" 또는 "미정"으로 표시.
