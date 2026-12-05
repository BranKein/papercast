# iPhone 앱 (Flutter)

2026-12-05 결정: 휴대폰 앱은 **Flutter, 지금은 iPhone만**이에요. 사용자의 기존 Flutter 앱 `~/IdeaProjects/yometeku`와 같은 구조·스택을 써서 익숙한 패턴을 재사용해요. 결정 기록은 [ADR 0003](../adr/0003-flutter-ios-app.md).
(처음 기획의 Expo 안은 버렸어요.)

## 1. 하는 일

- **듣기**: 에피소드 목록, 백그라운드 재생·잠금화면 제어, 배속, 이어듣기(재생 위치를 서버에 저장)
- **스트리밍 또는 오프라인 다운로드** (2026-12-06 결정): 백엔드에 올라간 오디오를 바로 스트리밍하거나 내려받아 두고 들어요. 아래 2.1절
- **다운로드 관리 화면**: 내려받은 에피소드만 모아 보기, 전체·개별 용량 표시, 개별·일괄 삭제, 다 들은 것 자동 정리 옵션
- **대본 보며 듣기**: `script.vtt` 기준으로 지금 말하는 대사 강조, 리뷰 탭
- **큐 보기·간단 조작**: 순서 바꾸기, 지금 바로, 빼기, 추천에서 큐로 추가, **목표 단계 고르기·올리기**(리뷰만 / 리뷰+대본 / 팟캐스트) (큰 정리는 데스크톱에서)
- **리뷰 읽기**: 리뷰만 목표인 항목도 라이브러리에서 읽기
- **상태**: 일꾼 마지막 연결 시각, 열린 워치독 알림([watchdog](../ops/watchdog.md))
- 👍/👎 평점
- (나중) **프롬프트 보기·되돌리기**: 버전 기록 보기와 "이 버전으로 되돌리기"만. 편집은 데스크톱에서 ([prompts](prompts.md))

## 1.1 스트리밍·다운로드

| | 스트리밍 | 다운로드 |
|---|---|---|
| 주소 받기 | `GET /episodes/{id}/audio?mode=stream` → 짧은 서명 GET URL(15분) | `GET /episodes/{id}/audio?mode=download` → 서명 URL(15분) + `sha256`, 크기 |
| 재생 | `just_audio`가 URL로 바로 재생(S3가 Range 요청 지원 → 넘겨 듣기 가능) | 로컬 파일 재생 |
| URL이 만료되면 | 403을 받으면 새 URL을 받아 **같은 위치부터** 이어서 | 받는 도중 만료 → 새 URL로 이어받기(Range) |
| 끝난 뒤 | 저장 안 함(플레이어 캐시만) | 받은 뒤 `sha256` 확인, 앱 전용 폴더(`Application Support`, 파일 보호 켬, iCloud 백업 제외)에 저장, `drift`에 기록 |

- 기본 동작(설정): 와이파이에서 새 에피소드 자동 다운로드 켬/끔, 셀룰러에서 스트리밍 허용 켬/끔, 다운로드 저장 한도(예: 2GB).
- 다 들은 것 자동 정리: 끔 / 다 듣고 1일 뒤 / 7일 뒤 삭제. 평점 👍은 남기기 옵션.
- 오프라인이면 내려받은 것만 재생 가능, 재생 위치는 로컬에 쌓았다가 연결되면 `/progress`로 올림(마지막 시각 기준으로 합침).
- 보안: 서명 URL과 기기 등록은 [security](security.md) 4.6a. 로그아웃하거나 이 iPhone이 폐기되면 내려받은 파일을 지워요.

## 2. yometeku에서 가져올 것

| 영역 | yometeku (`app/`) | papercast `mobile/` |
|---|---|---|
| 상태 관리 | `flutter_riverpod` | 그대로 |
| 화면 이동 | `go_router` (`lib/shared/router`) | 그대로 |
| 로컬 DB | `drift` + `drift_flutter` | 다운로드한 에피소드(파일 경로·크기·sha256·받은 시각·다 들은 시각)·재생 위치 캐시 |
| 모델 | `freezed` + `build_runner` | API 응답 모델 |
| 다국어 | `flutter_localizations` + `l10n/app_ko.arb` | 한국어만, 같은 방식 |
| 로컬 알림 | `flutter_local_notifications` | 다운로드 완료 등 앱 안 알림 |
| 폴더 구조 | `lib/core`, `lib/features/<기능>`, `lib/shared/{providers,router,shell}` | 같은 구조: `features/{episodes,player,downloads,queue,status,settings}` |
| 린트 | `flutter_lints` | 그대로 |

실행은 하지 않아요. 진행 상태는 `/status`·`/queue`로 보여 줘요([design/screens](../design/screens.md) 7절).

새로 필요한 것: `just_audio` + `audio_service`(백그라운드 재생·잠금화면), `google_sign_in`(iOS 클라이언트 ID), `flutter_secure_storage`(토큰), HTTP는 `dio` 또는 `http`.

## 3. 알림 (푸시)

- **지금: ntfy.** 워치독·완료 알림은 Lambda/일꾼이 ntfy 토픽에 보내고, iPhone의 ntfy 앱이 받아요. 계정·유료 개발자 계정이 필요 없어요. 알림을 누르면 `papercast://episodes/<id>` 딥링크로 앱을 열 수 있게 클릭 URL을 넣어요. (2026-12-05 사용자 결정)
- **나중: 앱 푸시.** 유료 Apple Developer 계정이 생기면 FCM(`firebase_messaging`) → APNs로 앱 자체 푸시를 붙이고 ntfy를 대체해요. 그때 [data-model](data-model.md)의 `Device` 항목을 써요.

## 4. 설치

- 무료 Apple 계정: Xcode로 내 iPhone에 직접 설치, 7일마다 다시 설치해야 해요.
- 유료 계정($99/년)이 생기면 TestFlight로.
