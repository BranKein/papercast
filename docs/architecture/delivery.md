# 전달과 알림

> 플랫폼 버전([overview](overview.md))에서는 오디오·대본이 S3에 올라가고, iPhone 앱(Flutter, [mobile-app](mobile-app.md))·데스크톱 앱·개인 RSS(서명된 주소)로 들어요. 아래 C안이 그 방향이에요.
> 알림은 ntfy를 계속 쓰고(워치독 포함, [watchdog](../ops/watchdog.md)), 유료 Apple 개발자 계정이 생기면 앱 푸시로 바꿔요.

## 1. 어디서 들을까

| 방법 | 설정 | 장점 | 단점 |
|------|------|------|------|
| **A. iPhone 앱·데스크톱 앱** ★ | 오디오·대본이 S3에 올라가고 앱이 받아 재생 | 백그라운드 재생, 대본 보며 듣기, 재생 위치·"다 들음"을 시스템이 앎 | 앱을 만들어야 함 ([mobile-app](mobile-app.md)) |
| B. iCloud Drive / Google Drive 폴더 | `episode.m4a`를 동기화 폴더로 복사 | 간단, 오프라인 | 플레이어 기능(배속·이어듣기) 약함 |
| C. 개인 팟캐스트 RSS | 오디오+`feed.xml`을 정적 파일로 공개 위치(예: Cloudflare R2, 추측 불가능한 URL)에 올림 | Apple 팟캐스트·Overcast 등에서 구독, 배속·이어듣기, 새 편 자동 다운로드 | 파일이 외부 저장소에 올라감 (서버 아님, 정적 파일만) |
| D. Tailscale로 내 Mac의 RSS 직접 서빙 | Mac에서 정적 서버, 휴대폰도 tailnet에 연결 | 외부 저장소 없음 | Overcast·Pocket Casts는 자기 서버에서 피드를 가져가서 tailnet 주소를 못 읽음 → 휴대폰에서 직접 피드를 받는 앱만 가능 |

**추천: A, 나중에 C.** NotebookLM·Gemini는 쓰지 않아요(2026-12-06). 
C는 "내 결과물만 정적 파일로 올리는 것"이라 외부 서버에서 Claude를 돌리는 것과는 달라요. 그래도 외부 업로드라 켜기 전에 한 번 더 결정([roadmap](../product/roadmap.md) 열린 질문).

## 2. 알림

| 채널 | 방법 | 비고 |
|------|------|------|
| **ntfy** ★ | `curl -d "..." ntfy.sh/<추측 불가능한 토픽>` → 휴대폰 ntfy 앱 | 무료, 계정 불필요, 클릭 시 열 URL·버튼 지원 |
| Telegram 봇 | Bot API로 메시지 + 오디오 파일 첨부 | 텔레그램 안에서 바로 재생 가능 |
| macOS 알림 | `osascript -e 'display notification ...'` | Mac 앞에 있을 때만 |
| Claude 앱 알림 | 예약 작업(A안 트리거)이면 실행 결과가 Claude 앱 세션에 남음 | 추가 설정 0 |

알림 내용 예:
```
🎧 새 에피소드 (오늘 2/4)
Attention Sinks in Long-Context LMs (2026, NeurIPS)
추천 이유: 지금 연구 중인 KV 캐시 압축과 직접 관련
길이 24분 · [앱에서 듣기]
```

- 묶음 알림 옵션: 개별 알림 대신 **하루 2번(아침·저녁) 요약**
- 아침 요약에는 "오늘 추천된 논문" 목록도 포함 ([paper-discovery](../research/paper-discovery.md) 4절)
- 실패 알림은 따로, 바로: "Codex 연결 끊김 — 설정 > 연결에서 다시 로그인"

## 3. 피드백

- **평점(👍👎)은 받지 않아요**(2026-12-15 사용자 결정, [decisions](../product/decisions.md)). 신호는 앱이 이미 아는 **다 들음 기록**, 추천에서 **관심 없음**(숨김), **건너뜀**뿐이에요.
- 그래서 ntfy 알림에 평점 버튼을 달거나 그 버튼을 받으려고 Mac이 외부 요청을 받거나 토픽을 구독(폴링)할 필요가 없어요. 알림은 보내기만 해요.
