# 로드맵·리스크·열린 질문

## 1. 단계별 계획

### 0단계 — 검증 스파이크 (1~2일) ★ 제일 먼저
가장 불확실한 건 NotebookLM 자동화예요. 코드를 짜기 전에 손으로 확인합니다.
- [ ] `notebooklm-py` 설치, (가능하면 전용 계정으로) 로그인
- [ ] 논문 1편: 노트북 생성 → PDF·리뷰 업로드 → **한국어** 오디오 생성 → 다운로드까지 CLI로 성공
- [ ] 형식·길이·언어 플래그 실제 이름 확인, 생성 시간 측정
- [ ] 5시간 안에 몇 편까지 되는지 쿼터 체감 측정
- [ ] `claude -p`로 리뷰 1편 생성, 기존 claude.ai 프로젝트 결과와 품질 비교, 사용량 확인

- [ ] 같은 논문으로 **대본(Codex) + Qwen3-TTS 로컬**, **같은 대본 + Gemini TTS** 오디오도 만들어 NotebookLM과 나란히 들어 보기 ([audio-script-tts](../research/audio-script-tts.md))
- [ ] `codex exec`가 PDF를 직접 읽는지, 아니면 `pdftotext` 텍스트를 넘겨야 하는지 확인

### 1단계 — MVP 파이프라인 (1주)
- 큐(SQLite) + CLI(add/list/move/target/tick/status), **목표 단계, tick에서 남은 단계 이어서, 수동 실행(`--item --until`), 중지**
- Fetcher(arXiv·OA PDF), Reviewer(**Claude·Codex 엔진 어댑터**, 작업 폴더 읽기 전용 실행), NotebookLMPyBackend, ntfy 알림
- Claude Desktop 예약 작업으로 6시간마다 `papercast-cli tick`
- 성공 기준: 1주 동안 수동 큐 논문이 사람 손 없이 하루 2편 이상 생성

### 2단계 — 추천 엔진 (1~2주)
- S1 인용 그래프, S4 키워드·arXiv, S3 연구 프로필 순서로 추가
- 아침 추천 요약 알림(평점은 두지 않음, 2026-12-15)
- launchd로 트리거 이전

### 3단계 — 백엔드 + 워치독 (1~2주, [overview](../architecture/overview.md))
- API(Lambda(Python) + DynamoDB + S3) + Google 로그인 → **자체 토큰·기기 등록**, 사용자별 데이터 분리와 다른 사용자 404 테스트, 서명 URL 업로드 + 해시 확인, 감사 로그·요청 한도 ([security](../architecture/security.md) 6절)
- Mac 일꾼이 클라우드 큐를 따르도록 전환
- 일꾼 하트비트 + **2시간 워치독**(EventBridge Scheduler → Lambda → ntfy) ([watchdog](../ops/watchdog.md))
- 개인 RSS 피드
- vibe-coding-playground 연결: `ideas/papercast.md`(2026-12-05 작성), 저장소·vibe-infra 스택은 사용자가 정한 뒤

### 3.5단계 — 화면 설계 ([design](../design/README.md), [ADR 0013](../adr/0013-ui-design-docs-then-html-prototype.md))
- [x] (a) 문서: 정보 구조·흐름·화면 목록·화면별 상태 (2026-12-06 초안)
- [ ] (b) **HTML 프로토타입**: Codex가 클릭되는 HTML 파일 하나로(가짜 데이터, [screens](../design/screens.md)의 모든 화면·상태). 기획팀이 브리프 작성 → 사용자 확인 → 문서 고침
- 백엔드·일꾼과 나란히 진행 가능(서로 안 막음)

### 4단계 — PC 데스크톱 앱 (2~3주, [desktop-app](../architecture/desktop-app.md), [runner](../architecture/runner.md))
- 첫 1~2일 GPUI 스파이크(카드 → 큐 끌기, Finder PDF 끌어 놓기, 키체인, 메뉴 막대 + 창 닫아도 살아 있기). 막히면 Tauri 2 / egui
- (c) HTML 프로토타입을 GPUI로: 메인 셸, 큐 사이드바(단계 점·목표 단계), 항목 상세, 라이브러리·플레이어, 설정(엔진·연결·기기)
- **실행 주체로 전환**: 백그라운드 서비스가 일꾼 실행·스케줄·하트비트, Claude·Codex 연결 버튼. launchd·예약 작업은 대안으로

### 5단계 — iPhone 앱 (2주, [mobile-app](../architecture/mobile-app.md))
- Flutter(yometeku 구조): 백그라운드 재생, 대본 보며 듣기, 오프라인 다운로드, 큐 보기
- 유료 Apple Developer 계정이 생기면 FCM→APNs 앱 푸시로 ntfy 대체

### (나중) 웹, 품질 자동 점검, 주간 리포트

### 수시 — 공식 API 전환 (구글 발표 시)
- Gemini Notebook API에 "Generating artifacts"가 열리면 `GeminiNotebookApiBackend` 구현, 업로드부터 단계적으로 이전

## 2. 리스크

| 리스크 | 가능성 | 영향 | 대응 |
|--------|:-----:|:----:|------|
| notebooklm-py가 구글 변경으로 고장 | 중~높 | 높음 | 즉시 알림, 리뷰는 계속 쌓기, 라이브러리 업데이트 대기·브라우저 자동화 비상 경로, 공식 API 전환 준비 |
| 비공식 사용으로 구글 계정 제한 | 낮~중 | 높음 | 팟캐스트 전용 계정, 하루 4편 이하, 호출 간격 |
| NotebookLM 쿼터 정책 변경 | 중 | 중 | 쿼터 오류 감지·백오프, 편수 설정으로 조절 |
| NotebookLM 로그인 세션 만료 | 높음 | 중 | 매일 `auth refresh`, 만료 시 알림 |
| Claude 사용량 과다 | 중 | 중 | 사용률 확인 후 리뷰 건너뛰기, 모델 선택, 추천 랭킹은 상위 30개만 |
| Mac이 잠들어 실행 누락 | 높음 | 낮음 | Keep awake, `pmset` 예약 기상, 놓친 실행 보충 |
| 추천 품질이 낮아 안 듣게 됨 | 중 | 중 | 연구 프로필 기반 S3 우선, 피드백 학습, 아침에 빼기 쉽게 |
| 유료 논문 PDF 못 구함 | 중 | 낮음 | `needs_pdf` + inbox 폴더 |
| 대본+TTS 품질이 NotebookLM보다 떨어짐 | 높음 | 중 | 편집 패스, few-shot 예시, 클라우드 TTS 비교, 직접 들어 보며 계속 조정 |
| 로컬 TTS의 한국어 발음(영어 용어) 문제 | 중 | 중 | `tts_text`에 한글 발음 표기, 용어 사전 |
| 클라우드 API 공개 노출 | 낮음 | 높음 | Google ID 토큰 + 허용 이메일 목록, 오디오는 서명 URL, RSS는 추측 불가능한 토큰 주소 |
| GPUI가 1.0 전이라 깨지거나 AI가 코드를 잘 못 씀 | 중~높 | 중 | 커밋 고정, 스파이크 먼저, 막히면 Tauri 2 / egui ([desktop-app](../architecture/desktop-app.md)) |
| 워치독 알림이 너무 시끄러움 | 중 | 낮음 | 중복 방지·12시간 재알림·조용한 시간·쿼터 대기 예외 ([watchdog](../ops/watchdog.md)) |
| 공개 ntfy 토픽 이름이 새면 알림이 보임 | 낮음 | 낮음 | 추측 불가능한 토픽, 알림에 비밀 값 안 넣기, 필요하면 접근 토큰 |

## 3. 결정할 것 (열린 질문)

1. ~~기존 Claude 리뷰 프로젝트 지침~~ → 사용자가 `worker/prompts/review.md`에 직접 붙여 넣는 중 (2026-12-06)
2. NotebookLM을 **메인 계정**으로 돌릴지, **팟캐스트 전용 계정**을 새로 만들지
3. 기본 주기: **6시간 × 1편(하루 4편)** vs **12시간 × 2편**
4. 리뷰 엔진·모델: Claude Opus / Sonnet / Codex — 설정에서 단계별로 고를 수 있게 됨([engines](../architecture/engines.md)). 기본값은 비교 후
5. 듣는 곳: NotebookLM 앱으로 충분한지, 개인 RSS(외부 정적 저장소 업로드)까지 갈지
6. 알림 채널: ntfy vs Telegram
7. `research/` 폴더에 넣을 연구 자료의 범위 (초안·노트를 Claude에게 보여 줘도 되는지)
8. (선택) Google Cloud Podcast API 접근 신청을 해 볼지 — 되면 가장 안정적인 대안
9. ~~Team Harness와 ponytail을 쓸지~~ → 둘 다 씀 (2026-12-05)
10. 기본 오디오 방식: NotebookLM vs 대본+로컬 TTS vs 대본+클라우드 TTS (0단계 비교 후)
11. 클라우드 TTS에 돈을 쓸지(한 편 수백 원~천 원), 로컬만 쓸지
12. ~~클라우드 백엔드~~ → AWS 서버리스 ([ADR 0004](../adr/0004-aws-serverless-backend.md))
13. 코드 저장소를 지금 `~/papercast`에 둘지, `vibe-papercast`로 만들어 vibe-coding-playground 서브모듈로 연결할지 (아이디어 문서는 2026-12-05에 씀)
14. ~~휴대폰 앱~~ → Flutter, iPhone만 ([ADR 0003](../adr/0003-flutter-ios-app.md)). 워치독 알림은 ntfy 먼저 (2026-12-05)
15. 유료 Apple Developer 계정($99/년)을 만들지 — 앱 푸시·TestFlight에 필요
16. 웹 화면을 언제 만들지 (지금은 낮은 우선순위)
17. ~~"파이프라인 실행" 엔진 단계~~ → 없음. 파이프라인은 Python 코드, LLM은 리뷰·대본·랭킹에서만 (2026-12-06). 옛 질문: 대안 트리거(Claude Desktop 예약 작업 / Codex 자동화)에서 tick을 부르는 에이전트인지, 업로드 PDF 제목 읽기 같은 작은 보조 작업인지 ([engines](../architecture/engines.md) 1절)
18. ~~일꾼 위치~~ → Rust는 GUI에만, 파이프라인·일꾼은 Python (2026-12-06, [ADR 0009](../adr/0009-desktop-app-runs-worker.md))
19. ~~가입~~ → 누구나 Google로, 등급 Free/Plus/Pro는 운영자 수동 부여 (2026-12-06, [membership](membership.md))
20. 남에게 나눠 줄 때 운영자가 리뷰·오디오를 볼 수 있다는 점을 받아들일지, 종단 암호화를 할지 ([security](../architecture/security.md) 7절)
21. ~~앞 단계 시점~~ → 별도 레인 없이 6시간 tick에서 이어서, 수동 실행은 유지 (2026-12-06). ([worker-pipeline](../architecture/worker-pipeline.md) 3.3)
22. 남에게 줄 Mac 앱의 서명·공증(유료 Apple Developer 계정, 15번과 같은 계정)
23. ~~"리뷰만"을 하루 편수에서 덜 셀지~~ → 리뷰·대본만은 안 셈, 하루 한도는 오디오 업로드에만 (2026-12-06). 등급별 정확한 값은 아직 제안 ([membership](membership.md) 2절)
24. ~~관리 도구 형태~~ → 운영자 전용 관리 웹 (2026-12-06). 배포 위치는 같은 스택 안 추가(A안) 제안 ([membership](membership.md) 4.1)
