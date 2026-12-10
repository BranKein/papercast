# 실행 주체: 데스크톱 앱의 백그라운드 서비스

사용자 요청(2026-12-06): **데스크톱 앱이 실행 주체.** T3 Code처럼 로컬 Claude·Codex를 연결하는 버튼(설치 감지, 로그인 확인, 연결 테스트)이 있고, 앱 안의 백그라운드 서비스가 6시간마다 스케줄을 돌려요. 앱 창을 닫아도 메뉴 막대와 로그인 항목으로 계속 돌아요. 결정 기록: [ADR 0009](../adr/0009-desktop-app-runs-worker.md).

## 1. 구조

```
Papercast.app (Rust + GPUI, 프로세스 하나)
├── 창 (닫을 수 있음)                    화면: ../design/
├── 메뉴 막대 아이콘                      상태·지금 실행·일시 정지·창 열기·끝내기
└── 백그라운드 서비스 (앱이 떠 있는 동안 항상)
    ├── 스케줄러: 6시간마다 tick, 사용자의 수동 실행(지금 실행 / 항목 지금 리뷰), 중지
    ├── 감독: 일꾼 자식 프로세스 실행·진행 이벤트 읽기·시간 제한·재시작
    ├── 하트비트: 30분마다 POST /worker/heartbeat (일꾼이 안 돌 때도)
    ├── 연결 확인: Claude·Codex·NotebookLM 상태 주기 확인
    └── 잠자기 처리: 깨어나면 놓친 실행 확인, 실행 중엔 잠들기 막기
              │
              ▼ spawn
        papercast-cli (Python, 앱이 함께 설치, 계약: cli.md)
        papercast-cli tick | run --item <id> [--until <stage>]  (--events jsonl)
```

- **일꾼은 Python 그대로**, 앱이 자식 프로세스로 띄워요. 2026-12-06 사용자 확정: Rust는 GUI에만, 파이프라인·일꾼은 Python([ADR 0001](../adr/0001-python-worker.md) 유지). TTS(Qwen3)·`notebooklm-py`가 Python이라 다시 짤 이유가 없어요.
- 앱과 일꾼은 **표준 출력 JSON 줄**로 이야기해요: `{"event":"stage","item":"…","stage":"review","state":"running","pct":40}` 등. 앱은 이걸로 진행 상태를 바로 보여 주고, 같은 내용은 일꾼이 백엔드에도 보고해요(iPhone이 봄).
- 한 번에 일꾼 하나: 파일 잠금 `data/papercast.lock`. 다른 트리거(4절)와도 같은 잠금을 써요.

### 1.1 진행 보기와 중지 (2026-12-06 사용자 결정)

- 화면에 늘 보이는 것: **지금 어떤 논문이 어느 단계인지**(엔진·모델·경과 시간·%), 이번 tick에 남은 항목, 엔진별 남은 사용량.
- **중지 버튼**: 상단 상태 칩의 활동 팝오버, 큐의 "지금 하는 중" 항목, 항목 상세, 메뉴 막대. 누르면 앱이 일꾼 프로세스 그룹에 SIGTERM → 일꾼은 지금 단계를 `pending`으로 돌리고(실패로 세지 않음) 작업 폴더를 지우고 잡은 작업을 풀어 준 뒤 끝나요. 10초 안에 안 끝나면 SIGKILL.
- **사용량 때문에 멈춤**: 단계 시작 전에 엔진의 남은 사용량이 설정 기준 아래면 폴백하거나, 폴백이 없거나 막히면 tick을 멈춰요. 이유를 이벤트 `{"event":"stopped","reason":"usage_low","engine":"claude","remaining_pct":18,"threshold_pct":20,"resets_at":"…"}`로 보내고(등급 하루 오디오 편수면 `reason:"daily_limit"` — 이때는 오디오만 멈추고 리뷰·대본은 계속), 화면에는 "Claude 남은 사용량 18% (기준 20%) — 수 23:00에 풀려요"처럼 보여요([engines](engines.md) 5절).

## 2. 창을 닫아도 계속 돌기

| 항목 | 방법 (제안, GPUI 스파이크에서 확인) |
|---|---|
| 창 닫기 | 마지막 창을 닫아도 앱은 안 끝남. Dock 아이콘 숨기기 선택(Accessory 모드) |
| 메뉴 막대 | 상태 아이콘(쉼·도는 중·경고), 메뉴: 다음 실행 시각, 지금 하는 일, "지금 실행", "일시 정지", "창 열기", "끝내기". GPUI에 상태 막대 API가 없으면 `tray-icon` 크레이트나 `objc2`로 `NSStatusItem` 직접 |
| 로그인 항목 | 설정 "로그인할 때 열기" → `SMAppService.mainApp` 등록(macOS 13+). 열릴 때 창 없이 메뉴 막대로만 |
| 잠자기 | 실행 중엔 `IOPMAssertion`으로 잠들기 막기. 깨어나면(`NSWorkspace` 깨어남 알림) 놓친 실행 확인. 정해진 시각에 깨우기(`pmset`)는 관리자 권한이 필요해서 안내만 |
| 앱이 죽으면 | 자식 일꾼도 같이 정리(프로세스 그룹). 다음 실행 때 잠금·남은 작업 회수 |

## 3. Claude·Codex 연결 버튼

설정 > 연결 화면([design/screens](../design/screens.md) D9-연결). 엔진마다 카드 하나.

```
┌ Claude Code ───────────────────────────────┐
│ ● 연결됨   v2.x  /opt/homebrew/bin/claude   │
│ 로그인: 구독 (Max)   주간 34% · 5시간 12%   │
│ [연결 테스트]  [다시 찾기]  [경로 직접 지정] │
└────────────────────────────────────────────┘
```

| 상태 | 뜻 | 버튼 |
|---|---|---|
| 찾지 못함 | 설치 안 됨 | "설치 방법" 링크, 경로 직접 지정 |
| 로그아웃 | 설치됐지만 로그인 안 됨 | "터미널에서 로그인" (터미널을 열어 `claude` / `codex login` 실행) |
| 연결됨 | 테스트 통과 | 연결 테스트 |
| 경고 | `ANTHROPIC_API_KEY`가 있음, 버전이 너무 옛것 | 설명 |
| 한도 | 사용 한도 넘음 | 폴백 설정으로 가기 |

확인 방법은 [engines](engines.md) 6절. 앱은 비밀을 받지 않아요. 로그인은 각 CLI가 하고, 앱은 결과만 봐요.
NotebookLM 연결(로그인 쿠키 상태, `auth refresh`)과 TTS 엔진(로컬 모델 내려받음 여부)도 같은 화면에 카드로 둬요.

## 4. 다른 트리거와의 관계

| 방식 | 지위 | 쓰는 경우 | 겹침 방지 |
|---|---|---|---|
| **데스크톱 앱 서비스** | **기본** | 보통 | 잠금 파일 |
| Claude Desktop 예약 작업 ("`papercast-cli tick` 실행하고 요약해 줘") | 대안 | 앱 없이 Claude 앱에서 기록을 보고 싶을 때 | 잠금 파일, 하트비트의 `trigger` 값 |
| launchd + `papercast-cli tick` | 대안 | 창 없는 Mac(서버처럼), 앱을 아직 안 만든 1~3단계 | 같음 |

- 셋 다 같은 `papercast-cli tick`을 불러서 코드는 하나예요. 1~3단계(앱 전)에는 launchd나 예약 작업으로 시작하고, 4단계에 앱으로 옮겨요.
- 앱이 다른 트리거의 실행을 보면(잠금·하트비트의 `trigger`) "다른 곳에서 실행 중"으로 보여 주고 자기 스케줄을 건너뛰어요.
- 하트비트는 누가 돌렸는지(`trigger: app|claude_desktop|launchd|manual`)를 같이 보내요.

## 5. 배포 (남에게 줄 때)

- `Papercast.app` 안에 `uv` 실행 파일과 일꾼 패키지(wheel)를 넣어요. 처음 실행 때 `~/Library/Application Support/Papercast/worker/`에 가상환경을 만들어요(Python도 `uv`가 받아 옴).
- 무거운 TTS 모델은 처음 쓸 때 받기(설정에서 진행률).
- Developer ID 서명·공증 필요 → 유료 Apple Developer 계정([roadmap](../product/roadmap.md) 열린 질문). 혼자 쓸 때는 로컬 빌드.
- 자동 업데이트는 나중(Sparkle 등).
