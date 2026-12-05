# 개발 도구 추천: 스킬·플러그인·MCP·하네스 (2026-12 조사)

Papercast는 Python(일꾼·Lambda), Rust + GPUI(데스크톱), Flutter(iPhone), AWS(Terraform)가 섞인 저장소이고, Claude Code와 Codex 두 에이전트로 만들어요([AGENTS.md](../../AGENTS.md)).
아래 별 수·절약률은 대부분 블로그·목록 사이트 수치라 **확인 안 된 값**이에요. 설치 전에 공식 저장소를 꼭 확인하세요.

## 1. 한눈에: 추천 Top 5

| 순위 | 도구 | 한 줄 이유 |
|:-:|---|---|
| 1 | **Dart·Flutter MCP 서버 (공식)** | iPhone 앱 작업에서 분석·테스트·pub 관리·핫 리로드를 에이전트가 직접 |
| 2 | **RTK** | 셸 출력(테스트·빌드·git)을 줄여 Claude·Codex 사용량을 아낌. 사용량 한도가 빡빡한 Team Harness에 바로 이득 |
| 3 | **Codex 플러그인 (`codex@openai-codex`)** — 이미 설치 | 구현은 Codex, 리드는 Claude라는 A안의 핵심. `/codex:rescue`, `/codex:review` |
| 4 | **ponytail** — 이미 설치 | 필요한 만큼만 쓰게 해서 diff·리뷰 비용을 줄임 |
| 5 | **AWS MCP 서버 (공식)** | Lambda·DynamoDB·EventBridge 상태 확인과 문서 검색. 쓰기는 Terraform으로만 |

다음 후보: iOS 시뮬레이터 도구(이 데스크톱 앱에 이미 내장된 iOS Simulator 도구 또는 XcodeBuildMCP), Figma MCP(디자인팀을 만들 때), superpowers(골라서).

## 2. 도구별

| 도구 | 하는 일 | papercast에 맞는 이유 | 설치 | 위험 |
|---|---|---|---|---|
| **RTK** (`rtk-ai/rtk`) | 에이전트가 읽는 셸 출력을 압축하는 Rust CLI 프록시. 훅이 `git status` → `rtk git status`처럼 바꿔 줌. 60~90% 절약 주장 | `cargo build`, `flutter test`, `pytest` 출력이 길어서 효과가 큼. Claude·Codex 둘 다 지원 | `brew install rtk` → `rtk init -g`(Claude Code), Codex용 플래그 따로 → 확인 `rtk gain` | 이름이 같은 다른 크레이트가 있어 `cargo install rtk`는 엉뚱한 걸 깔 수 있음. 출력을 줄이다 오류 줄을 빼먹을 수 있음 → 이상하면 원래 명령으로 |
| **ponytail** (설치됨) | 최소 코드만 쓰게 하는 스킬 + `/ponytail-review`, `/ponytail-audit`, `/ponytail-debt` | 여러 언어가 섞인 저장소에서 쓸데없는 추상화를 막음 | 이미 `ponytail@ponytail`(local) | 너무 아끼다 테스트를 빼먹지 않게 리뷰에서 확인 |
| **Codex 플러그인** (설치됨) | Claude Code 안에서 Codex에 일 넘기기·리뷰·대화 넘기기(`/codex:transfer`) | Team Harness A안 그대로 | 이미 `codex@openai-codex` | Codex는 GPUI 같은 자료 적은 영역에 약함 → 브리프에 참고 파일 경로 필수 |
| **Dart·Flutter MCP 서버** (공식, 실험적) | 코드 분석·자동 수정, `pubspec` 관리, 테스트 실행, 실행 중인 앱 확인 | `mobile/` 작업 전부 | Dart 3.9+ 필요. `claude mcp add --transport stdio dart -- dart mcp-server` (Codex는 `~/.codex/config.toml`에 같은 명령) | 실험적이라 자주 바뀜 |
| **iOS 시뮬레이터 도구** | 빌드·설치·실행·탭·스크린샷 | 검증팀이 iPhone 앱을 직접 써 보기 | Claude 데스크톱 앱 내장 도구(추가 설치 없음) 또는 `claude mcp add XcodeBuildMCP -- npx -y xcodebuildmcp@latest mcp` | XcodeBuildMCP는 저장소 주인이 바뀐 이력이 있어(getsentry/cameroncooke) 출처 확인. 시뮬레이터는 한 번에 한 세션만 |
| **AWS MCP 서버** (공식, 이 환경에 연결됨) | AWS API 읽기, 문서 검색, 스킬 | 워치독·Lambda 상태, DynamoDB 항목 확인 | 이미 연결됨(`aws-mcp`) | 쓰기 권한이 있으면 실수로 리소스를 바꿀 수 있음 → 읽기 전용 역할로, 변경은 vibe-infra Terraform PR로만 |
| **Figma MCP** (공식, 연결됨) | 디자인 읽기·쓰기 | 데스크톱·iPhone 화면 시안을 만들 때 | 이미 연결됨(`figma-desktop`) | 디자인팀을 안 만들면 필요 없음 |
| **superpowers** | TDD·디버깅·계획 등 구조화된 스킬 묶음(14개 안팎). Claude Code·Codex 둘 다 | 일꾼 파이프라인처럼 로직이 많은 곳에 TDD 스킬이 유용 | 공식 저장소의 마켓플레이스 설치법을 따를 것(npm 패키지 이름이 출처마다 다름) | 스킬이 많아 ponytail·Team Harness 규칙과 충돌 가능(예: 자체 계획 파일). **필요한 스킬만** 켜기 |
| **Spec Kit** (GitHub, 명세 주도) | `specify` → `plan` → `tasks` → `implement` 흐름과 명세 파일 | 기획팀이 이미 문서·ADR을 쓰고 있어 형식만 맞추면 Codex 브리프로 바로 씀 | `uvx --from git+https://github.com/github/spec-kit.git specify init` | 문서가 이중으로 생김(`docs/` vs `specs/`). 쓴다면 이슈별 명세만 `specs/`에 두고 기획 문서는 `docs/` 유지 |
| **Caveman** 등 응답 압축 스킬 | 에이전트의 말투를 짧게 해 출력 토큰 절약 | 리드 세션 대화 비용 | 플러그인 | 한국어 문서 품질이 떨어질 수 있음 → 문서 쓰는 세션엔 끄기 |
| **graphify** (설치됨, 전역) | 코드·문서를 지식 그래프로 | 저장소가 커진 뒤 구조 질문에 | `/graphify` | 지금은 문서뿐이라 필요 없음 |
| **Beads (`bd`)** (사용 중, 2026-12-06) | 저장소 안(`.beads/`)에 두는 이슈 트래커. 의존 관계·하위 이슈·`bd ready`(막힌 것 없는 할 일) | Claude·Codex 둘 다 같은 이슈를 CLI로 보고 닫음, 커밋된 파일만 보는 Codex에 맞음. Linear 대신 | 매니저가 설치·초기화(앞이름 `pc`, 커밋 7b7ba1c). 보기: `bd list`, `bd show <id>`, 터미널 화면 `bv` | 원격 저장소가 없어 다른 기기와 동기화는 아직 안 됨(`.beads/issues.jsonl`은 내보낸 파일) |

Rust·GPUI 전용 MCP는 쓸 만한 게 없어요. 대신 `rust-analyzer`가 켜진 상태에서 `cargo check`/`cargo clippy` 결과를 쓰고, Zed·gpui-component 소스를 로컬에 받아 두고 브리프에 경로를 넣는 게 가장 효과적이에요.

## 3. 하네스 비교: Team Harness와 다른 방식

사용자는 Team Harness(매니저 + 분야별 리드 + 이슈별 서브세션, Claude 리드 + Codex 구현)를 쓰기로 했어요. 다른 방식에서 빌려 올 만한 것만 적어요.

| 방식 | 특징 | 빌려 올 것 |
|---|---|---|
| **Claude Code Agent Teams** (공식, 실험적) | 리드 하나가 팀원 세션을 만들고 서로 메시지. 기본은 같은 작업 폴더 공유, 토큰을 많이 씀 | 없음에 가까움. Team Harness가 이미 워크트리 분리로 더 안전 |
| **BMAD Method** | 분석가 → PM → 아키텍트 → 스크럼마스터 → 개발 → QA 역할을 문서(쪼갠 PRD·아키텍처)로 넘김 | **문서를 이슈 단위로 잘게 쪼개 넘기는 습관**: Codex 브리프에 PRD 전체가 아니라 관련 절만 붙이기 |
| **Spec Kit** | 명세 → 계획 → 작업 목록 → 구현을 명령으로 고정 | **작업 목록(tasks) 형식**: 리드가 큰 이슈를 Codex 작업으로 쪼갤 때 같은 틀(목표·파일·완료 조건) 쓰기 — 이미 Team Harness 브리프 7항목과 거의 같음 |
| **claude-flow / Ruflo** | 여왕-일꾼 구조로 많은 Claude 인스턴스를 오케스트레이션 | 빌려 올 것 없음. 무겁고 불안정하다는 평이 많고, 구독 계정 사용 정책 문제 소지 |
| **superpowers식 스킬 팩** | 계획·TDD·리뷰를 스킬로 강제 | **검증 단계의 TDD 체크리스트**만 검증팀 가이드에 넣기 |

요약: Team Harness가 이 프로젝트 규모(혼자, 여러 언어, 사용량 한도)에 맞아요. 빌려 올 건 ① 이슈별로 쪼갠 명세 조각, ② tasks 형식의 Codex 브리프, ③ 검증 체크리스트 정도예요.

## 4. 출처

- [rtk-ai/rtk](https://github.com/rtk-ai/rtk), [Homebrew rtk](https://formulae.brew.sh/formula/rtk)
- [Dart and Flutter MCP server (Flutter 문서)](https://docs.flutter.dev/ai/mcp-server)
- [XcodeBuildMCP](https://github.com/getsentry/XcodeBuildMCP)
- [superpowers 소개 (MindStudio)](https://www.mindstudio.ai/blog/what-is-superpowers-plugin-claude-code), [Claude Code·Codex 스킬 Top 10 (Analytics Vidhya)](https://www.analyticsvidhya.com/blog/2026/08/best-skills-claude-code-codex-cli/), [Codex 플러그인 모음 (Firecrawl)](https://www.firecrawl.dev/blog/best-codex-plugins)
- [Claude 멀티 에이전트 생태계: Claude Flow, Ruflo, Agent Teams](https://codex.danielvaughan.com/2026/04/09/claude-multi-agent-ecosystem/), [Agent Teams (Addy Osmani)](https://addyosmani.com/blog/claude-code-agent-teams/), [BMAD vs Spec Kit](https://medium.com/@mariussabaliauskas/a-comparative-analysis-of-ai-agentic-frameworks-bmad-method-vs-github-spec-kit-edd8a9c65c5e)
