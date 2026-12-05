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
