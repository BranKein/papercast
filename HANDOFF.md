# HANDOFF — 1차 세션 정리 (2026-12-06)

1차 세션(매니저·기획팀·POC팀)을 정리하고 T3 Code에서 새로 시작할 때 **가장 먼저 읽는 파일**이에요. 그다음 [AGENTS.md](AGENTS.md), [docs/product/decisions.md](docs/product/decisions.md)를 읽어요.

## 지금 상태

- **기획 1·2차 끝**: PRD, 전체 구조, 보안, 백엔드·API·데이터 모델, 데스크톱·iPhone 앱, 회원 등급(Free/Plus/Pro, 오디오 업로드만 하루 한도), 관리 웹, 화면 설계 문서까지 `docs/`에 있어요. 색인은 [README.md](README.md).
- **오디오 POC 끝** (pc-jcl 닫힘): Codex가 심층분석(Deep Dive) 대본을 쓰고(writer → 길이를 코드로 재서 최대 2번 채우기 → editor), 로컬 Qwen3-TTS(mlx-audio)로 읽어요. 목소리는 지윤 v2 + 도현 v1로 확정, 20분짜리 전체 렌더는 안 하기로 했어요. 사용법은 [poc/README.md](poc/README.md), 결과물은 `poc/out/`(커밋 안 됨).
- **코드는 아직 없음**: `worker/`, `backend/`, `desktop/`, `mobile/`은 예정. `worker/prompts/review.md`는 빈 자리만 있어요.
- 저장소: `~/papercast`, 브랜치 `main`, **원격 없음**. 1차 리드 브랜치는 모두 `main`에 병합됨.

## 다음에 할 일

1. **브랜치 전략 정하기** — 사용자와 T3 Code에서 이야기하고 [AGENTS.md](AGENTS.md) "작업 규칙"과 `decisions.md`에 적어요. 정하기 전까지는 `main` + 작업별 브랜치, `--no-ff` 병합.
2. `bd ready`로 할 일 확인. 주요 이슈:
   - pc-cka 리뷰 지침 붙여 넣기 (`worker/prompts/review.md`, 사용자 몫)
   - pc-x9b.3 클릭 가능한 HTML 프로토타입 (Codex, 시작 전에 `/impeccable init`으로 `PRODUCT.md` 만들기)
   - pc-dc9 / pc-dc9.1 MVP Python 일꾼 이슈 쪼개기
   - pc-f75(.1/.2/.3) 백엔드·워치독, pc-xmi(.1) 데스크톱 GPUI, pc-d47 iPhone
   - POC 뒷일: pc-b0b(조사 문서에 POC 결과 반영), pc-418(장 번호를 코드가 계산), pc-95z(편집 패스 쓸모 확인)
   - 취소한 것: pc-jcl.4 Gemini TTS 비교, pc-jcl.5 NotebookLM 스파이크(NotebookLM·Gemini 제외 결정)
3. 사용자 결정 대기: pc-4bp 저장소 위치(`~/papercast` 유지 vs `vibe-papercast` 서브모듈), 그 밖의 열린 질문은 [roadmap.md](docs/product/roadmap.md) 3절.

## 다시 시작하는 법 (Team Harness)

- 매니저 세션 1개 + 필요한 분야의 리드만 만들어요(예: 기획, 디자인/프로토타입, 일꾼 개발, 백엔드, 데스크톱, 모바일, 검증). 리드는 Claude, 구현은 Codex(7항목 브리프).
- 이슈는 Beads(`bd`, 앞이름 `pc`). Linear는 안 써요. 하위 세션 이름·브랜치는 이슈 ID로 시작.
- 리드 노트 `TEAM_STATUS.md`, 매니저 노트 `MANAGER_NOTES.md`는 커밋하지 않아요(`.gitignore`).

## 이 Mac에 설치·설정된 것

- Beads `bd`·`bv`, ponytail 플러그인(로컬), Impeccable 스킬(Claude·Codex 모두 저장소에 커밋), Qwen3-TTS·OmniVoice(POC용, `poc/.venv`).
- **사용자가 직접 할 일**: Codex에서 `/hooks`로 `.codex/hooks.json`(Impeccable 검사 훅)과 ponytail 훅 2개를 한 번 승인.
- `~/vibe-coding-playground`의 papercast 아이디어 문서 커밋(318c3fb)은 **로컬에만 있고 push 안 함**.
