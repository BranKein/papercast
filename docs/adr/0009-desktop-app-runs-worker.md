# 0009. 데스크톱 앱이 실행 주체

- 상태: 확정 (2026-12-06 사용자 확정: Rust는 GUI에만, 파이프라인·일꾼은 Python)
- 날짜: 2026-12-06
- 바뀌는 것: [worker-pipeline](../architecture/worker-pipeline.md)의 트리거 추천(Claude Desktop 예약 작업 → launchd)

## 맥락

처음엔 Claude Desktop 예약 작업이나 launchd가 `papercast-cli tick`을 불렀어요. 사용자는 T3 Code처럼 앱에서 로컬 Claude·Codex를 연결하고, 앱이 스케줄을 돌리기를 원함(2026-12-06).

## 결정

Papercast 데스크톱 앱 안의 백그라운드 서비스(메뉴 막대 상주, 로그인 항목)가 스케줄·일꾼 실행·하트비트·연결 확인을 맡아요. 일꾼은 Python 그대로 두고 앱이 자식 프로세스로 띄워요. Rust는 GUI에만 써요. Claude Desktop 예약 작업과 launchd는 **대안**으로 남기고 같은 `papercast-cli tick`과 잠금 파일을 써요.

## 이유

연결 상태·진행 상황을 한 곳에서 보고 고칠 수 있음. 남에게 나눠 줄 때 설치가 앱 하나로 끝남. 일꾼을 Python으로 두면 TTS·notebooklm-py를 그대로 씀.

## 대가

앱이 떠 있어야 함(창은 닫아도 됨). 앱 안에 Python 실행 환경(uv)을 넣어야 함. GPUI에서 메뉴 막대·로그인 항목을 직접 붙여야 할 수 있음(스파이크 항목).

## 자세히

[architecture/runner](../architecture/runner.md)
