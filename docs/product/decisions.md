# 결정 기록 (날짜순)

사용자가 정한 것을 날짜순으로 적어요. 구조에 영향이 큰 결정은 [ADR](../adr/README.md)에 따로 있어요. 아직 안 정한 것은 [roadmap](roadmap.md) 3절.

| 날짜 | 결정 | 자세히 |
|---|---|---|
| 2026-12-05 | 이름 Papercast, 위치 `~/papercast` | [README](../../README.md) |
| 2026-12-05 | Team Harness와 ponytail 플러그인을 이 프로젝트에 씀 | [AGENTS.md](../../AGENTS.md) |
| 2026-12-05 | Mac 일꾼·파이프라인·POC는 Python | [ADR 0001](../adr/0001-python-worker.md) |
| 2026-12-05 | PC 화면은 Rust + GPUI 데스크톱 앱, 웹은 낮은 우선순위 | [ADR 0002](../adr/0002-rust-gpui-desktop.md) |
| 2026-12-05 | 휴대폰은 Flutter, iPhone만, yometeku 구조 재사용 | [ADR 0003](../adr/0003-flutter-ios-app.md) |
| 2026-12-05 | 백엔드는 AWS 서버리스 | [ADR 0004](../adr/0004-aws-serverless-backend.md) |
| 2026-12-05 | 로그인은 Google ID 토큰 + 허용 이메일 목록 | [ADR 0005](../adr/0005-google-login.md) |
| 2026-12-05 | 백엔드가 2시간마다 일꾼을 감시하고 늦으면 휴대폰에 알림 | [ADR 0006](../adr/0006-two-hour-watchdog.md) |
| 2026-12-05 | 워치독 알림은 ntfy 먼저, 앱 푸시(FCM→APNs)는 나중 | [watchdog](../ops/watchdog.md) |
| 2026-12-05 | vibe-coding-playground에 아이디어 문서로 올림 | [deploy](../ops/deploy.md) |
| 2026-12-06 | 대본·리뷰·랭킹·NotebookLM 프롬프트를 백엔드에 버전으로 저장하고 앱에서 고치기·되돌리기, 에피소드마다 쓴 버전 기록 | [ADR 0007](../adr/0007-prompts-in-backend.md) |
| 2026-12-06 | 대본 기본 형식은 NotebookLM 심층분석(Deep Dive) 방식(동료 두 명, 목표 선언 오프닝, 비판은 본론 곳곳에), 최소 20분 | [audio-script-tts](../research/audio-script-tts.md) |
| 2026-12-06 | TTS는 당분간 Qwen3 유지, 지윤 목소리는 다시 설계(v2), 두 진행자 모두 또렷한 진행자 톤 (OmniVoice는 목소리는 낫지만 느림) | [audio-script-tts](../research/audio-script-tts.md) |
| 2026-12-06 | 지금은 혼자 쓰지만 여러 사용자에게 나눠 줄 수 있는 구조로: 사용자별 데이터 분리, 사용자마다 자기 Mac 일꾼, Google 로그인 위에 자체 토큰·기기 등록 | [ADR 0008](../adr/0008-multi-user-and-own-tokens.md), [security](../architecture/security.md) |
| 2026-12-06 | 데스크톱 앱이 실행 주체(메뉴 막대·로그인 항목, 6시간 스케줄, Claude·Codex 연결 버튼). Claude Desktop 예약 작업·launchd는 대안 | [ADR 0009](../adr/0009-desktop-app-runs-worker.md) |
| 2026-12-06 | 리뷰·대본·랭킹 등 단계마다 Claude/Codex와 모델을 고르고, 한도면 폴백 | [ADR 0010](../adr/0010-per-stage-engines.md) |
| 2026-12-06 | 리뷰 프롬프트도 백엔드 프롬프트 관리에 넣고 Codex로도 리뷰 (사용자 지침은 `worker/prompts/review.md`에 직접 붙여 넣음) | [prompts](../architecture/prompts.md) 1.1 |
| 2026-12-06 | 논문마다 목표 단계(리뷰만 / 리뷰+대본 / 팟캐스트), 오디오만 쿼터·스케줄에 묶음 | [ADR 0011](../adr/0011-per-paper-target-stage.md) |
| 2026-12-06 | UI 설계는 Figma 없이 문서 → Codex HTML 프로토타입 → GPUI | [ADR 0013](../adr/0013-ui-design-docs-then-html-prototype.md), design |
| 2026-12-06 | **Rust는 GUI(데스크톱 앱)에만**, 파이프라인·일꾼은 Python | [ADR 0009](../adr/0009-desktop-app-runs-worker.md) |
| 2026-12-06 | ~~대본은 작가 → (부족하면 채우기) → 편집자 → (부족하면 채우기) → 자동 검사~~ (대체됨: 2026-12-15 행). 채우기(`script_expander`)는 **합쳐서 최대 2번**. 분량은 **최소만**(오디오 20분, Qwen3 실측 약 420자/분 → 약 8,400자 이상), 상한 없음 | [audio-script-tts](../research/audio-script-tts.md) 2절, [prompts](../architecture/prompts.md) |
| 2026-12-06 | iPhone 앱은 백엔드 오디오를 **스트리밍** 또는 **오프라인 다운로드**, 다운로드만 모아 보는 화면(용량, 개별·일괄 삭제, 다 들은 것 자동 정리). 주소는 짧은 서명 URL, iPhone도 기기로 등록 | [mobile-app](../architecture/mobile-app.md) 1.1, [security](../architecture/security.md) 4.6a |
| 2026-12-06 | 이슈 관리는 Linear 대신 **Beads(`bd`)**, 앞이름 `pc` | [AGENTS.md](../../AGENTS.md) "이슈 관리", [tooling](../dev/tooling.md) |
| 2026-12-06 | 나중에도 기억할 결정은 정한 자리에서 바로 이 파일에 적고, 작업 방식이 바뀌면 AGENTS.md도 고침(대화에만 남기지 않음) | [AGENTS.md](../../AGENTS.md) |
| 2026-12-06 | 일꾼은 데스크톱 앱이 실행하는 Python 자식 프로세스. GUI에 지금 어떤 논문이 어느 단계인지, **중지 버튼**, 사용량 때문에 멈추면 그 이유가 보여야 함 | [runner](../architecture/runner.md) 1.1 |
| 2026-12-06 | 엔진별(Claude·Codex 각각) **"남은 사용량이 ○% 아래면 논문을 돌리지 않음"** 기준을 설정에 둠 | [engines](../architecture/engines.md) 2·5절 |
| 2026-12-06 | 리뷰·대본은 따로 바로 돌리지 않고 **6시간 tick에서 같이**: 이미 된 단계는 건너뛰고 이어서. 사용자가 원할 때 먼저 돌리는 수동 실행은 유지 | [ADR 0011](../adr/0011-per-paper-target-stage.md) |
| 2026-12-06 | "파이프라인 실행" 엔진 단계는 없음. 파이프라인은 Python 코드가 돌리고 LLM은 리뷰·대본(작가·채우기·편집)·추천 랭킹에서만 | [ADR 0010](../adr/0010-per-stage-engines.md) |
| 2026-12-06 | **가입은 누구나 Google로**(확정). Google Drive 저장 방식은 안 씀. AI 사용량은 각 사용자 구독이라 운영자 부담 아님, 운영자 비용은 S3·CloudFront·API → 저장 한도·보관 기간·요청 한도 | [backend](../architecture/backend.md) 5절, [ADR 0014](../adr/0014-open-signup-and-tiers.md) |
| 2026-12-06 | 회원 등급 Free / Plus / Pro: Free 하루 1편, 위 등급은 더 많이(예: 4편), 저장 용량도 등급별(값은 제안). **결제는 지금 없음**, 운영자가 Google 이메일 기준으로 수동 부여(가입 전 이메일도 미리 지정) | [membership](membership.md), [ADR 0014](../adr/0014-open-signup-and-tiers.md) |
| 2026-12-06 | 운영자용 회원 관리(목록·찾기·초대·등급 변경·사용량·정지·새 가입 막기), 관리자 권한·감사 로그 | [membership](membership.md) 4절, [security](../architecture/security.md) 4.9 |
| 2026-12-06 | 지금은 **Pro 사용자 한 명** 기준으로 개발·테스트, 등급 한도 적용과 관리 도구는 자리만 잡고 배포 때 구현 | [membership](membership.md) 5절 |
| 2026-12-06 | 하루 편수 한도는 **오디오(에피소드) 업로드에만**. 리뷰만·대본까지만인 논문은 세지 않음 | [membership](membership.md) 2절, [scheduling](../ops/scheduling.md) 2절 |
| 2026-12-06 | 운영자 회원 관리 도구는 **별도 관리 웹**(운영자 전용, 관리자 역할 + 감사 로그). CLI는 만들지 않음 | [membership](membership.md) 4절, [ADR 0014](../adr/0014-open-signup-and-tiers.md) |
| 2026-12-06 | 화면 디자인은 **Impeccable** 스킬을 써서 AI풍 디자인을 피함. Claude·Codex 둘 다 프로젝트 범위로 설치, 텔레메트리 끔 | [AGENTS.md](../../AGENTS.md) "화면 디자인" |
| 2026-12-06 | Codex에게 맡길 수 있는 일은 Codex에게 맡김(구현, 프로토타입, 대본 생성, 리뷰·검증 라운드). Claude는 앱 도구가 필요한 일만 | [AGENTS.md](../../AGENTS.md) "Team Harness" |
| 2026-12-06 | **오디오 POC 마무리**: 대본(Codex 심층분석, 채우기 루프) + 로컬 Qwen3 TTS 경로로 진행. 목소리는 지윤 v2(또렷한 라디오 진행자 톤) + 도현 v1로 확정. 20분 전체 렌더는 하지 않음. NotebookLM 스파이크·Gemini TTS 비교는 보류 | [poc/README.md](../../poc/README.md), Beads pc-jcl |
| 2026-12-06 | **브랜치 전략**: `main` + 이슈별 `pc-<id>` 브랜치(워크트리), 리드가 검토 후 `--no-ff` 병합, 분야별 통합 브랜치 없음 | [AGENTS.md](../../AGENTS.md) "작업 규칙" |
| 2026-12-06 | 이 프로젝트의 Claude 주간 사용량 상한은 80% | [AGENTS.md](../../AGENTS.md) "사용량 한도" |
| 2026-12-06 | ponytail을 Codex에도 전역 설치(`codex plugin add ponytail@ponytail`, v5.3.3). Codex `/hooks` 승인은 사용자 몫 | [AGENTS.md](../../AGENTS.md) "작업 규칙" |
| 2026-12-06 | Codex에게 일을 맡길 때 Codex CLI 백그라운드 대신 **T3 Code Codex 서브스레드**(`delegate_task`, provider `codex`)로 만듦 | [AGENTS.md](../../AGENTS.md) "Team Harness" |
| 2026-12-06 | **GUI 없이도 돌아가게 먼저**: Python 일꾼에 큐 + `papercast-cli`(PDF 넣기·리뷰·음성·상태·tick, `--json`, 다른 Claude·Codex도 부를 수 있게)와 6시간 스케줄(GUI 없을 땐 launchd)을 먼저 만들고, Rust GUI(desktop/)는 완전한 골격(스캐폴딩)만. GUI는 나중에 같은 CLI를 부르는 얇은 껍데기. 개발팀 리드는 2026-12-06 05:45(KST)부터 작업 | [ADR 0009](../adr/0009-desktop-app-runs-worker.md), [runner](../architecture/runner.md) |
| 2026-12-06 | 사용자에게 하는 **답변은 반드시 한국어**(Claude·Codex 모두, 보고·질문 카드 포함). 코드·식별자·커밋 메시지는 영어 | [AGENTS.md](../../AGENTS.md) "작업 규칙" |
| 2026-12-06 | **NotebookLM·Gemini는 완전히 제외**: 오디오는 대본 + 로컬 TTS(Qwen3)만. 프로토타입·설정·코드에 선택지로 넣지 않고, 관련 이슈(pc-jcl.4, pc-jcl.5, pc-c8r)는 닫음. 기존 문서의 NotebookLM 언급은 기획팀이 정리(조사 문서는 참고용 보관) | [AGENTS.md](../../AGENTS.md) "작업 규칙" |
| 2026-12-06 | 남은 사용량이 15% 아래(5시간·주간, Claude·Codex 각각)면 작업을 멈추고 초기화 시각 직후로 `schedule_task` 예약해 이어서 함 | [AGENTS.md](../../AGENTS.md) "사용량 한도" |
| 2026-12-06 | Codex 모델은 일 난이도로 나눔: 간단한 작업 `gpt-6.1-sol`(추론 low~medium), 복잡·위험한 작업 `gpt-6.2-sol`(medium~high). 단가는 둘 다 입력 $2/출력 $10 | [AGENTS.md](../../AGENTS.md) "Team Harness" |
| 2026-12-06 | 프로토타입에 디자인 시스템을 입히고 색 세트 후보 3개를 바꿔 볼 수 있게 함(세부 버튼·구성은 사용자가 나중에 피드백) | [PRODUCT.md](../../PRODUCT.md) |
| 2026-12-06 | 프로토타입에 **디자인 시스템 토큰(글꼴·간격·모서리·그림자)과 색 세트 3개(먹·지하철·청자) × 라이트/다크**를 입힘(구조·흐름은 그대로). 색 세트는 제안이고 사용자가 고르면 확정 | [PRODUCT.md](../../PRODUCT.md) "디자인 방향", prototype |
| 2026-12-06 | **Codex 엔진 읽기 범위**: 읽기 전용 샌드박스 플래그만으로는 작업 폴더 밖(~/.ssh 등)을 읽을 수 있어서, Papercast 전용 Codex 권한 프로필을 만들어 읽기를 작업 폴더(`<home>/jobs/<job_id>`)로 제한. Papercast가 만드는 파일·업로드 PDF는 전부 한 보관 폴더(`<home>` = `~/Library/Application Support/Papercast/`)에 모음 | [security](../architecture/security.md) 3.1, [cli](../architecture/cli.md) 1.1 |
| 2026-12-06 | **CLI 계약 확정(개발팀 리드)**: `papercast-cli`의 명령·종료 코드·JSON 봉투·`jsonl` 이벤트·항목 ID·단계 상태는 [cli.md](../architecture/cli.md)가 기준. 데이터 폴더는 `PAPERCAST_HOME`/`--home`(기본 `~/Library/Application Support/Papercast/`), 락은 `papercast.lock` 하나. `tick --if-due`로 launchd가 자주 깨워도 6시간 간격 유지. 일꾼은 표준 라이브러리만 쓰고 TTS 무거운 의존성은 extra `tts`에만 | [cli.md](../architecture/cli.md) |
| 2026-12-06 | Codex 사용량 절약: `gpt-6.1-sol`은 목록에 없어(모델은 `gpt-6.2-sol` 하나뿐) 추론 강도를 high→medium으로 낮춰 위임 | [AGENTS.md](../../AGENTS.md) "Team Harness" |
| 2026-12-06 | **`tick`/`run` SIGTERM 정리 방식**: 시그널 핸들러는 모듈 플래그(`engines.base.cancel`)만 세우고, `run_cli`가 0.2초마다 플래그를 보고 엔진 자식 프로세스 그룹을 죽임(엔진이 새 세션으로 떠서 워커만 죽으면 고아가 되기 때문). 멈춘 단계는 `pending`, 종료 코드 0. 종료 코드는 5(사용량 멈춤)·6(실패 단계)·7(`needs_pdf`) 중 큰 값 | [cli.md](../architecture/cli.md) 4.7 (pc-dc9.11b) |
| 2026-12-06 | **`service` LaunchAgent 모양**: 30분마다 + 로그인 때 `tick --if-due`를 부르는 plist 하나. `--interval-hours`는 plist가 아니라 `config.toml`의 `tick_interval_hours`가 정하므로 plist에 넣지 않고 안내만 함. install은 bootout 후 bootstrap으로 멱등, 실제 등록은 사용자 승인 뒤에만(개발·테스트는 dry-run과 가짜 launchctl) | [cli.md](../architecture/cli.md) 4.8 (pc-dc9.13) |
| 2026-12-06 | **리뷰 지침 v3 채택**: 사용자의 Paper Review Writing Guideline v3(헤더 `Title/Venue/One line summary`, ML 5섹션·CHI 6섹션, 마지막에 저자 Limitations)를 리뷰 출력 형식으로 씀. **"더 읽을거리" 섹션 삭제**, "한 줄 요약"은 비워 두고 사용자가 직접 씀, 리뷰에 연구 프로필은 넣지 않음. 추천 후보의 새 출처와 [+큐] 버튼 재설계는 기획팀 몫 | [review-and-podcast](../architecture/review-and-podcast.md) |
| 2026-12-06 | **설정 > 화면 모양**(색 세트·밝기 라이트/다크/시스템·화면 구조)을 D9에 추가, iPhone은 M7 설정에 색 세트·밝기만. 값은 한 곳에 저장해 프로토타입 도구 막대와 공유 | [PRODUCT.md](../../PRODUCT.md) "디자인 방향", Beads pc-fjb |
| 2026-12-06 | 코드 저장소는 `~/papercast` 그대로 두고 `vibe-coding-playground`에 서브모듈(`projects/papercast`)로만 등록. 원격은 github.com/BranKein/papercast | [AGENTS.md](../../AGENTS.md) |
| 2026-12-06 | 기본 주기 확정: 6시간에 1편(하루 4편) | [runner](../architecture/runner.md) |
| 2026-12-06 | 추천 후보 출처 3가지 모두 사용: 읽은 논문의 인용·참고문헌(Semantic Scholar), 분야·키워드 구독 신규 논문(arXiv+Claude 순위), 학회 새 논문(CHI 등) 구독. 직접 넣기도 유지 | [pc-deq](../../.beads/issues.jsonl) |
| 2026-12-06 | iPhone에 **설정 탭(M8)**을 따로 둠(탭 6개): 화면 모양·계정·알림(ntfy)·다운로드·재생·정보. 엔진·주기·일꾼 설정은 데스크톱 전용. M7의 화면 모양 행은 M8로 이동 | Beads pc-tiv |
| 2026-12-06 | `main` 병합 때마다 매니저가 바로 push(그때그때). 개발 순서: 휴대폰보다 **데스크톱 앱(GPUI) 먼저**. iPhone 다운로드 탭은 설정 탭 안으로 합침 | [AGENTS.md](../../AGENTS.md) |
| 2026-12-06 | iPhone **다운로드 탭 제거**(탭 5개: 듣기·큐·추천·상태·설정). 받은 에피소드 목록·저장 공간·상태는 설정 > 다운로드의 "받은 에피소드 보기"(M7, 설정 탭 하위 화면)로 합침 | Beads pc-mgs |
| 2026-12-06 | **실행 로그를 한 곳에 상세히**(사용자 요청): `<home>/logs/papercast.jsonl` 하나에 이벤트, 엔진 호출(종료 코드·시간·`stderr_tail`), 형식 검사 실패, 단계 실패·예외를 JSONL로 남김. 프롬프트·논문 전문·토큰은 안 남김, 10 MiB에서 한 번 회전 | [cli.md](../architecture/cli.md) "실행 로그" |
| 2026-12-06 | **데스크톱(GPUI) 먼저, 휴대폰 보류**. 화면은 `papercast-cli --json`을 부르는 얇은 껍데기. 이슈는 pc-xmi 아래 D1~D13(데스크톱)·W1~W2(일꾼) | [pc-xmi](../../.beads/) |
| 2026-12-06 | **gpui-component는 먼저 시험해 보고 정함**: 첫 이슈(pc-xmi.3)에서 붙여 보고, 우리 토큰으로 덮을 수 있으면 쓰고 아니면 직접 만듦. 결과는 이 표에 기록 | pc-xmi.3 |
| 2026-12-06 | **노선도(line) 구조 테마는 이번 데스크톱 구현에서 제외**: 색 세트 3개 × 라이트/다크/시스템만. 노선도는 나중 이슈 | [PRODUCT.md](../../PRODUCT.md) |
| 2026-12-06 | **CLI에 데이터가 없는 화면(첫 실행 안내·추천·프롬프트 편집·계정/기기)은 가짜(고정 샘플) 데이터로 화면만 만듦**. 데이터 출처가 정해지면 교체 | pc-xmi.15 |
| 2026-12-06 | **설정 읽기·쓰기 CLI(`config get/set`)를 추가**: 앱의 설정 화면이 같은 설정 파일을 CLI로 읽고 씀 | pc-xmi.16 |
| 2026-12-06 | **대본 길이 목표는 약 20~25분, 에피소드가 30분을 넘으면 경고**(스모크 에피소드가 31분이었음) | pc-xmi.17 |
| 2026-12-06 | **gpui-component는 쓰지 않음**(pc-xmi.3 시험 결과): ① 우리 GPUI(Zed `ce8287d`)와 못 섞음. 옛 0.5.1은 `gpui 0.2.2` 기준이라 이 커밋에서 컴파일 오류 120개, 최신 0.12.0은 자체 GPUI 스냅샷(`gpui-pre` 0.3.15 = Zed `a36d485`, 11/29)에서만 빌드돼 쓰려면 GPUI 의존성을 통째로 갈아야 함. ② 갈아 끼우면 빌드·실행은 되고 `Theme::update`로 색·글꼴·모서리를 덮을 수 있지만, 토큰이 ~200개라 우리 18개 토큰을 일일이 대응시켜야 하고 기본 모양이 shadcn풍이라 PRODUCT.md의 "AI풍 피하기"와 어긋남. ③ 릴리스 빌드 60초→103초, 실행 파일 10.8MB→21.1MB(버튼 하나만 써도). 위젯은 직접 만듦 | [desktop/README](../../desktop/README.md) |
| 2026-12-06 | config get/set CLI 구현 | [cli.md](../architecture/cli.md) 4.9절, pc-xmi.16 |
| 2026-12-06 | 데스크톱 외관 설정은 `config.toml`의 `ui.palette`/`ui.mode`에 저장 | [cli.md](../architecture/cli.md) 6절, pc-xmi.19 |
| 2026-12-06 | **데스크톱 단축키 확정**: ⌘B = 레일 접기/펴기, ⌘⇧B = 큐 열기/닫기 (그 밖에 ⌘K 검색, ⌘N 논문 넣기, Space 재생/정지, ⌘, 설정, ⌘1~4 이동) | [desktop/README](../../desktop/README.md) |
| 2026-12-07 | **마일스톤 L 시작**: 백엔드 없이 이 Mac 로컬만으로 논문 넣기→리뷰→오디오→앱에서 듣기를 끝까지(추천·클라우드·휴대폰 제외), 구현은 Codex만. 기본 데이터 폴더는 `~/Library/Application Support/Papercast`(CLI 문서 기본값 유지), 앱에서 폴더 열기·위치 변경 제공 | 에픽 pc-hp5 |
| 2026-12-07 | **마일스톤 L 구현 완료(직접 확인 대기)**: 논문 넣기→리뷰→오디오→앱에서 듣기가 이 Mac 로컬만으로 이어지도록 데스크톱 앱 L1~L9를 구현·병합(구현은 Codex). 자동 검사는 통과, 화면·소리·알림·실제 엔진은 사람이 확인해야 함. 검증 중 `fake` 엔진이 폴백으로 진짜 엔진을 부르던 결함을 고침 | [직접 확인 목록](../dev/milestone-l-manual-check.md), 에픽 pc-hp5 |
| 2026-12-07 | **대기 중인 항목은 정보 탭에서 바로 "지금 실행"**: 다음 단계 칸의 버튼으로 그 항목만 목표 단계까지 이어서 실행(다른 실행이 돌면 비활성) | pc-cub |
| 2026-12-08 | **도현 목소리를 남성 후보 1번으로 교체**(2026-12-06의 "도현 v1" 대체; v1은 실제로 여성 음역이었음). 지윤 v2는 그대로 | pc-sd9 |
| 2026-12-08 | **대사마다 목소리가 달라지는 문제에 anchor 적용**: 사용자가 샘플을 듣고 "그 화자의 첫 생성 대사를 원본 참조에 붙여 계속 참조(anchor)"를 선택. 에피소드 안에서 화자별 첫 대사를 고정 참조로 사용 | pc-k4l |
| 2026-12-08 | **여러 Mac 로그인 대비**: 계정에 메인 Mac을 정하게 하고, **파이프라인 전체 관리(무엇을 언제 어느 Mac이 돌릴지)는 서버**가 함. LLM·TTS 실행은 계속 Mac에서만. TTS를 여러 Mac에 나눠 만드는 것은 사용자 제안(미정, 설계에서 검토). 설계·구현은 백엔드 단계에서 | pc-f75 |
| 2026-12-10 | **Codex 사용량을 끝까지 사용**: 이번 주기(12/11 00:39 초기화 전)에 한해 95% 멈춤 선을 풀고 한도에 닿을 때까지 Codex로 desktop·worker 이슈를 우선순위 순으로 진행. 닿아도 Claude로 돌리지 않음 | - |
| 2026-12-10 | **확정한 목소리 참조 파일(A·B)을 저장소에 두고 새 데이터 폴더에 자동 복사**(수동 복사 대신). 합성 음성이라 비밀 아님 | pc-kbm |
| 2026-12-10 | 확정한 목소리 참조 wav를 저장소(`worker/src/papercast/voices`)에 두고 새 데이터 폴더에 자동 복사 | pc-dkt |
| 2026-12-10 | 대본(자막) 보이는 방식은 설정 `ui.subtitle_style`(`list` / `chat`)로 고름, 기본 `list` | pc-gic |
| 2026-12-10 | **개발 실행과 설치한 앱의 데이터 공간 분리**: 설치한 앱(릴리스)은 실제 `Papercast` 폴더·`PapercastApp` 설정, 디버그 빌드(`cargo run`)는 기본으로 `Papercast-dev`·`PapercastApp-dev`. `PAPERCAST_HOME`·앱 설정의 `data_home`이 있으면 그쪽이 우선. 앱은 `desktop/scripts/bundle-app.sh`로 `.app`을 만들어 설치(ad-hoc 서명) | pc-4ou |
| 2026-12-10 | **가져오기(import) 기능 승인**: 라이브러리 [가져오기] 버튼 → 가져오기 탭(제목·오디오·리뷰 .md·선택 PDF·저자/연도/학회). 오디오·리뷰 중 하나는 필수. 오디오만 = 듣기 전용(대본·자막 안 만듦), 리뷰만 = 리뷰 완료 + 목표를 올리면 대본→오디오 이어감(PDF 칸은 선택), 둘 다 = 둘 다 완료. 가져온 단계는 `imported` 상태로 "가져옴" 표시. 화면에 특정 외부 서비스 이름은 쓰지 않음. 나중에 빠진 쪽 추가는 2차. 구현은 12/11 00:45 이후 Codex | pc-ayt, pc-2kn |
| 2026-12-10 | **들은 기록(청취 진행) 저장**: 에피소드마다 안 들음/듣는 중/다 들음 + 마지막 재생 위치를 로컬에 저장해 이어 듣기, 백엔드에도 같은 값을 저장해 나중에 iPhone 앱에서 이어서 재생(최신 갱신 시각 우선). 로컬 먼저, 백엔드 동기화는 백엔드 생긴 뒤 | pc-d7s |
| 2026-12-10 | **TTS 백엔드 Supertonic 3 채택(로컬)**: 목소리는 제임스(남)·릴리(여) 고정 프리셋, Qwen3는 선택지로 유지. **대본 페르소나 변경**: 진행자 둘을 쓰는 감독 시점이 아니라, 사용자가 준 자료를 읽고 토론하는 참여자 둘("사용자님이 주신 자료에 따르면…"), 사용자는 항상 "사용자님", 마지막에 둘 중 한 명이 일상·미래와 이어지는 열린 질문으로 확장 | pc-b7o, pc-n14 |
| 2026-12-10 | **TTS는 로컬 생성만**(ElevenLabs 연동 이슈 삭제). TTS 속도는 고정 1.2배가 아니라 **설정 탭의 TTS 섹션**에서 엔진 선택 + 샘플 듣기 + 속도 조절(기본 1.0). **백엔드·모바일 초기 버전을 P1로 올림**: 휴대폰은 새 논문 큐잉 없이 **만들어진 오디오 듣기(이어 듣기 포함)만**, 백엔드는 그에 필요한 최소(로그인, 목록, 오디오 올리기, 재생 URL, 진행 저장). TTS·대본 품질 이슈를 끝낸 뒤 시작 | pc-0j4, pc-hcz, pc-m8y |
| 2026-12-11 | 대본 길이 목표 상향: 최소 10,200자(목표 11,000~12,000자), 속도 설정(audio.speed)은 사용자 설정으로 분리 | pc-8xd |
| 2026-12-11 | **macOS 앱 아이콘 확정**: B4 낭독실의 흑연색·은회색 조합(B4-6)을 채택. 앱 번들에는 `desktop/app/assets/AppIcon.icns`를 사용 | [Figma 원본](https://www.figma.com/design/A2mJO1QTTdYI4SLc1WxnJ1/papercast-icon?node-id=5-127), pc-31w, pc-4xh |
| 2026-12-11 | **기기 pepper는 Lambda가 콜드 스타트 때 SSM SecureString에서 직접 읽음**(`DEVICE_PEPPER_SSM_PARAMETER`, Terraform은 이름만 전달해 tfstate에 값이 안 남음). S3 업로드 정리는 v0에서 `pending_upload_user_ids` 사용자별 규칙 그대로(최대 999명), 사용자 추가 절차는 backend/README.md | pc-yf7 |
| 2026-12-11 | **기기 등록 방식**: 데스크톱 설정 탭의 '폰과 연결' 버튼(시스템 브라우저 Google 로그인 → 기기 등록 → 키체인 저장). 연결 코드 방식은 쓰지 않음 | pc-p75 |
| 2026-12-11 | **단계마다 실제로 쓴 모델을 기록·표시**: 일꾼이 응답의 모델명(Claude `modelUsage`, Codex stderr `model:`)을 `model_used`로 단계 기록(`models` 부품별, `fallback_used`)에 남김. "CLI 기본"은 `--setting-sources ""`·`--ignore-user-config` 때문에 설정 파일로 알 수 없어서 실행에서 관찰한 값(`observed_models.json`)을 보여 줌(없으면 Codex는 카탈로그 추정, Claude는 "아직 모름"). 폴백 모델 설정 `engines.<단계>.fallback_model` 추가, 모델 이름은 모양 검사 후 저장(목록에 없어도 막지 않고 경고). `rank`는 일꾼에 없어 제외 | pc-4by |
| 2026-12-12 | **엔진 설정·설정 탭·다시 만들기 후속 5건**: (C) 주 엔진은 항상 고를 수 있고 폴백이 주 엔진과 같아지면 반대 엔진으로 자동 전환(폴백 없음 유지) — pc-1j8. (B) 설정 > 엔진은 리뷰·대본 두 카드, 대본 쓰기·늘리기·다듬기는 한 엔진+모델로 한꺼번에 저장 — pc-uvj. (D) 모델은 입력칸 대신 드롭다운(`papercast-cli engines` 목록 + CLI 기본, 목록에 없는 저장값도 항목으로, '직접 입력…' 항목 유지) — pc-dqv. (E) 설정 탭은 항목 목록 → 상세 화면 + '← 설정' — pc-l09. (A) 라이브러리에서 단계별 엔진·모델 표시(옛 에피소드는 '기록 없음')와 제자리 '다시 만들기'(리뷰부터/대본부터/오디오만, 엔진·모델 선택은 선택 사항): 같은 에피소드 id로 덮어쓰고 폰에는 파일이 바뀌면 다시 올라감. 늘리기·다듬기만 다시는 안 함. 새 항목으로 만드는 D12 '다른 버전으로 다시 만들기'(pc-b5m)와는 별개 | pc-tiu |
| 2026-12-15 | **추천 화면 출처·[+큐] 재설계**: 필터 칩·카드 배지는 후보 출처 3가지(인용·참고문헌 / 분야·키워드 / 학회 새 논문)로 교체, 카드에 출처가 담긴 추천 이유 한 줄. 내 연구·비슷한 논문·탐험은 점수 신호로만. 카드 [+큐]는 기본 목표('오디오까지')로 한 번에 넣고, 목표 단계는 추천 상세 [+큐 ▾]에서 고름. 프로토타입에서 리뷰의 '더 읽을거리' 섹션 삭제 | pc-deq |
| 2026-12-15 | **👍👎 평점·이유 칩은 만들지 않음**(초기 기획에만 있었고 사용자가 따로 정한 적 없음 → 사용자가 '아예 빼기' 결정). 신호는 다 들음·관심 없음(숨김)·건너뜀뿐. 기획·화면·API·데이터 모델 문서에서 평점을 지움(PRD 성공 기준은 '다 들음 기록으로 측정'으로). 프롬프트 버전별 👍 비율도 없음(`docs/architecture/prompts.md`는 프롬프트 세션 몫이라 거기 남은 두 줄은 따로 지움) | pc-b5m |
| 2026-12-15 | **'다른 버전으로 다시 만들기'(D12)는 엔진·모델만 바꿔 새 큐 항목으로**: 원본은 그대로, 같은 논문의 새 에피소드(`-v2`, `-v3`…)로 만들고 상세에 '같은 논문의 다른 에피소드' 목록으로 각 버전의 엔진·모델을 다 보여 줌. 프롬프트 버전 선택은 프롬프트 구조가 정해진 뒤. 일꾼은 `remake --as-new`(리뷰부터/대본부터) | pc-b5m |
| 2026-12-15 | 대본은 작가 → 편집자(검사 오류 수정 + 구어체 교정) → 자동 검사. 채우기(script_expander)는 없앴고, 화자(A) 분량 비율 검사도 없앴어요(사용자 결정, 오디오 청취 후) | pc-i82 |
| 2026-12-16 | **wheel 설치본에도 기본 프롬프트가 들어감**: hatch `force-include`로 `worker/prompts/` → `papercast/default_prompts/`. 로더는 패키지 안 폴더가 있으면 그걸, 없으면(소스 체크아웃) `worker/prompts/`를 읽음. 이름을 `prompts`로 하면 모듈 `prompts.py`와 겹쳐서 `default_prompts` | pc-5ro |
| 2026-12-16 | NotebookLM·Gemini 언급 정리: 문서의 선택지·경로·연결 카드·로그인 만료 알림·notebooklm 지시문(`podcast` 프롬프트)을 지움. 남긴 곳: `docs/research/notebooklm.md`(맨 위에 참고용 보관 표시), `notebooklm-re/`, `decisions.md`·옛 ADR(역사), PRD 1절 As-is(옛 수작업), 제외 사실을 적은 문장 | pc-77v |
| 2026-12-16 | **알림 D13 '연결 끊김'은 Claude·Codex 실행 파일 사라짐과 로그인 풀림 두 가지**(사용자 선택, 폰 연결 끊김은 제외). 일꾼 `status --usage`가 `logged_in`(`claude auth status`·`codex login status`)을 알려 주고, 앱은 바뀔 때 한 번씩 macOS 알림. 알림 켜기·끄기 설정은 아직 없음 | pc-6t4 |
| 2026-12-17 | 한도 대기는 '대기'로 되돌려 큐 맨 위, '기다림(blocked)' 상태 제거, PDF 필요는 실패로 처리 | pc-nnu |
