# iPhone 앱 (Flutter)

2026-12-05 결정: 휴대폰 앱은 **Flutter, 지금은 iPhone만**이에요. 사용자의 기존 Flutter 앱 `~/IdeaProjects/yometeku`와 같은 구조·스택을 써서 익숙한 패턴을 재사용해요. 결정 기록은 [ADR 0003](../adr/0003-flutter-ios-app.md).
(처음 기획의 Expo 안은 버렸어요.)

## 1. 하는 일

- **듣기**: 에피소드 목록, 백그라운드 재생·잠금화면 제어, 배속, 이어듣기(재생 위치를 서버에 저장), 오프라인 다운로드
- **대본 보며 듣기**: `script.vtt` 기준으로 지금 말하는 대사 강조, 리뷰 탭
- **큐 보기·간단 조작**: 순서 바꾸기, 지금 바로, 빼기, 추천에서 큐로 추가, **목표 단계 고르기·올리기**(리뷰만 / 리뷰+대본 / 팟캐스트) (큰 정리는 데스크톱에서)
- **리뷰 읽기**: 리뷰만 목표인 항목도 라이브러리에서 읽기
- **상태**: 일꾼 마지막 연결 시각, 열린 워치독 알림([watchdog](../ops/watchdog.md))
- 👍/👎 평점
- (나중) **프롬프트 보기·되돌리기**: 버전 기록 보기와 "이 버전으로 되돌리기"만. 편집은 데스크톱에서 ([prompts](prompts.md))

## 2. yometeku에서 가져올 것

| 영역 | yometeku (`app/`) | papercast `mobile/` |
|---|---|---|
| 상태 관리 | `flutter_riverpod` | 그대로 |
| 화면 이동 | `go_router` (`lib/shared/router`) | 그대로 |
| 로컬 DB | `drift` + `drift_flutter` | 다운로드한 에피소드·재생 위치 캐시 |
| 모델 | `freezed` + `build_runner` | API 응답 모델 |
| 다국어 | `flutter_localizations` + `l10n/app_ko.arb` | 한국어만, 같은 방식 |
| 로컬 알림 | `flutter_local_notifications` | 다운로드 완료 등 앱 안 알림 |
| 폴더 구조 | `lib/core`, `lib/features/<기능>`, `lib/shared/{providers,router,shell}` | 같은 구조: `features/{episodes,player,queue,status,settings}` |
| 린트 | `flutter_lints` | 그대로 |

실행은 하지 않아요. 진행 상태는 `/status`·`/queue`로 보여 줘요([design/screens](../design/screens.md) 7절).

새로 필요한 것: `just_audio` + `audio_service`(백그라운드 재생·잠금화면), `google_sign_in`(iOS 클라이언트 ID), `flutter_secure_storage`(토큰), HTTP는 `dio` 또는 `http`.

## 3. 알림 (푸시)

- **지금: ntfy.** 워치독·완료 알림은 Lambda/일꾼이 ntfy 토픽에 보내고, iPhone의 ntfy 앱이 받아요. 계정·유료 개발자 계정이 필요 없어요. 알림을 누르면 `papercast://episodes/<id>` 딥링크로 앱을 열 수 있게 클릭 URL을 넣어요. (2026-12-05 사용자 결정)
- **나중: 앱 푸시.** 유료 Apple Developer 계정이 생기면 FCM(`firebase_messaging`) → APNs로 앱 자체 푸시를 붙이고 ntfy를 대체해요. 그때 [data-model](data-model.md)의 `Device` 항목을 써요.

## 4. 설치

- 무료 Apple 계정: Xcode로 내 iPhone에 직접 설치, 7일마다 다시 설치해야 해요.
- 유료 계정($99/년)이 생기면 TestFlight로.
