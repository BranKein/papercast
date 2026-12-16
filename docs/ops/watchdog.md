# 워치독: Mac 일꾼 감시 (2시간마다)

Mac이 잠들거나 꺼지거나 Claude·Codex 로그인이 풀리면 일꾼은 조용히 멈춰요. 일꾼 스스로는 "내가 멈췄다"고 알릴 수 없으니, **클라우드가 2시간마다 확인하고 휴대폰에 알려요.** (2026-12-05 사용자 결정, [ADR 0006](../adr/0006-two-hour-watchdog.md))

> 여러 사용자(2026-12-06): 워치독은 일꾼 기기가 등록된 **사용자마다** 같은 규칙으로 확인하고(GSI `WORKERS`로 하트비트를 훑음), 알림은 **그 사용자의** ntfy 토픽으로 보내요. `DAILY_SHORT`는 목표 단계가 `audio`인 항목만 세요. 엔진 한도로 `stopped` 이벤트가 발생하고 단계가 `pending`으로 돌아가면 정상 대기로 봐요.

## 1. 구조

```
EventBridge Scheduler  rate(2 hours)
        │
        ▼
watchdog Lambda (Python)  ── DynamoDB 읽기: Worker HEARTBEAT, Job, Episode, Settings, Alert
        │  늦은 게 있으면
        ▼
ntfy POST  (나중: FCM → APNs 앱 푸시)
```

- Lambda가 실패하면 알림도 안 가요 → Lambda `Errors` CloudWatch 알람 → SNS 메일로 "감시가 고장" 알림.
- 일꾼은 **하트비트**를 보내요: `POST /worker/heartbeat`를 매 tick 시작·끝, 그리고 30분마다(데스크톱 앱 서비스가, 대안 트리거면 launchd가). 내용: `last_seen_at`, 일꾼 버전, 마지막 tick 결과, 다음 tick 예정 시각, 쿼터 상태(엔진별 사용률, Claude 주간 사용률).

## 2. "늦었다"의 정의

| 알림 종류 | 조건 (기본값) | 뜻 |
|---|---|---|
| `WORKER_SILENT` | 마지막 하트비트가 **2시간 15분** 넘게 없음 (30분 하트비트 4번+ 놓침) | Mac이 꺼졌거나 잠들었거나 일꾼이 죽음 |
| `TICK_MISSED` | 일꾼이 알린 `next_tick_at` + **1시간**이 지났는데 그 뒤 실행 기록이 없음 (하트비트는 살아 있음) | 스케줄러(예약 작업·launchd)가 안 돎 |
| `JOB_STUCK` | 진행 중 Job의 `updated_at`이 단계별 한도를 넘음: `generating` 3시간, 그 밖의 단계 1시간 | 한 단계에서 멈춤 |
| `JOB_FAILED` | Job이 `failed`가 됨 (3회 실패) | 로그인 만료·라이브러리 고장 등. 오류 한 줄을 함께 보냄 |
| `DAILY_SHORT` | 22시 확인 때 오늘 완료 편수 < `min_episodes_per_day`(기본 1)이고 큐가 비어 있지 않음 | 하루 종일 제대로 못 만듦 |

예외 (알리지 않음):
- 하트비트가 **Claude·Codex 쿼터 때문에 쉬는 중**이라고 했으면 `TICK_MISSED`·`DAILY_SHORT`를 보내지 않아요(정상 대기).
- 큐가 비어 있으면 만들 게 없으니 `DAILY_SHORT`를 보내지 않아요.
- 설정에서 워치독을 끄면(여행 등) 아무것도 안 보내요.

## 3. 중복 방지

- 알림마다 `Alert` 항목 하나(`ALERT#<종류>[#<job>]`)를 두고, **DynamoDB 조건부 쓰기**로 "열린 알림이 없을 때만 새로 열기"를 해요. 같은 문제로 2시간마다 울리지 않아요.
- 열린 알림은 **12시간에 한 번만 다시 알려요**(`last_sent_at` 기준).
- 조건이 풀리면 `resolved_at`을 적고 "복구됨" 알림을 **한 번** 보내요.
- **조용한 시간**(설정 `quiet_hours`, 예: 0~7시)에는 보내지 않고 열어만 두었다가, 조용한 시간이 끝난 뒤 첫 확인 때 보내요. `JOB_FAILED`만 예외로 바로 보낼지 설정으로 정해요.

## 4. 휴대폰으로 보내는 방법

**지금: ntfy** (2026-12-05 사용자 결정)
- Lambda가 `https://ntfy.sh/<추측 불가능한 토픽>`에 POST. 토픽 이름은 SSM Parameter Store(SecureString)에 둬요.
- 헤더: `Title`, `Priority`(WORKER_SILENT·JOB_FAILED는 high), `Tags`, `Click: papercast://status`(앱이 있으면 앱의 상태 화면으로).
- 예: `⚠️ Mac 일꾼 응답 없음 (마지막 연결 3시간 전, 14:02)`.
- 공개 ntfy.sh 토픽은 이름을 아는 사람은 누구나 읽을 수 있어서, 알림에는 논문 제목 정도만 넣고 비밀 값은 넣지 않아요. 필요하면 ntfy 접근 토큰이나 자체 호스팅으로.

**나중: 앱 푸시**
- 유료 Apple Developer 계정이 생기면 Flutter 앱에 FCM(`firebase_messaging`)을 붙이고, Lambda가 FCM HTTP v1으로 보내요(FCM이 APNs로 전달). 앱이 로그인 때 `Device` 토큰을 등록해요.
- 바꿀 때 보내는 쪽은 `notify(kind, title, body, url)` 함수 하나만 바꿔요.

## 5. 설정 값 (Settings)

```toml
[watchdog]
enabled = true
heartbeat_stale_min = 135
tick_grace_min = 60
stuck_generating_min = 180
stuck_other_min = 60
min_episodes_per_day = 1
daily_check_hour = 22
renotify_hours = 12
quiet_hours = "00-07"
```
