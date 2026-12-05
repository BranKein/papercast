# 결정 기록 (ADR)

결정 하나에 파일 하나. 형식: 맥락 / 결정 / 이유 / 대가 / 자세히. 결정을 바꾸면 파일을 고치지 말고 새 ADR을 쓰고 옛 것의 상태를 "대체됨"으로 바꿔요.

| 번호 | 결정 | 상태 | 날짜 |
|---|---|---|---|
| [0001](0001-python-worker.md) | Mac 일꾼과 파이프라인은 Python | 확정 | 2026-12-05 |
| [0002](0002-rust-gpui-desktop.md) | PC 화면은 Rust + GPUI 데스크톱 앱 | 확정 | 2026-12-05 |
| [0003](0003-flutter-ios-app.md) | 휴대폰 앱은 Flutter, iPhone만 | 확정 | 2026-12-05 |
| [0004](0004-aws-serverless-backend.md) | 클라우드 백엔드는 AWS 서버리스 | 확정 | 2026-12-05 |
| [0005](0005-google-login.md) | 로그인은 Google ID 토큰 + 허용 이메일 목록 | 일부 대체됨 (0008) | 2026-12-05 |
| [0006](0006-two-hour-watchdog.md) | 2시간마다 일꾼 감시하고 휴대폰에 알림 | 확정 | 2026-12-05 |
| [0007](0007-prompts-in-backend.md) | 프롬프트는 백엔드에 버전으로 저장 | 확정 | 2026-12-06 |
| [0008](0008-multi-user-and-own-tokens.md) | 여러 사용자 구조, Google 로그인 위의 자체 토큰·기기 등록 | 확정 (가입 방식은 0014) | 2026-12-06 |
| [0009](0009-desktop-app-runs-worker.md) | 데스크톱 앱이 실행 주체 (Rust는 GUI만, 일꾼은 Python 자식 프로세스) | 확정 | 2026-12-06 |
| [0010](0010-per-stage-engines.md) | 단계별로 Claude·Codex와 모델을 고름, 남은 사용량 기준·폴백 | 확정 | 2026-12-06 |
| [0011](0011-per-paper-target-stage.md) | 논문마다 목표 단계, 6시간 tick에서 남은 단계만 이어서 (+수동 실행) | 확정 | 2026-12-06 |
| [0012](0012-least-privilege-llm-cli.md) | 로컬 LLM CLI는 작업 폴더 읽기 전용으로만 | 제안 | 2026-12-06 |
| [0013](0013-ui-design-docs-then-html-prototype.md) | UI 설계는 문서 → HTML 프로토타입 → GPUI | 확정 | 2026-12-06 |
| [0014](0014-open-signup-and-tiers.md) | 누구나 Google로 가입, 회원 등급은 운영자가 수동 부여 (결제 없음) | 확정 | 2026-12-06 |
