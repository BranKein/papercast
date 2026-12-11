# Papercast iPhone 앱

Flutter 3.47.7과 Dart 3.13.5로 만든 듣기 전용 v0 앱이에요. 저장된 세션이 있으면 앱을 열 때 에피소드로 바로 이동해요.

## 실행과 확인

```sh
cd mobile
flutter pub get
flutter run --dart-define=PAPERCAST_MOCK=true
flutter analyze
flutter test
flutter build ios --simulator --debug --no-codesign
```

`PAPERCAST_MOCK=true`에서는 Google 설정 없이 테스트 계정으로 로그인할 수 있어요. 목업 세션은 앱 프로세스가 종료되면 지워져요.

## 구조

- `lib/core`에 실행 설정을 둬요.
- `lib/features`에 로그인(`auth`), 에피소드 목록(`episodes`), 설정(`settings`), 재생(`player`)을 각각 둬요.
- `lib/core/api`에 OpenAPI 계약에 맞춘 모델·HTTP 클라이언트·가짜 API(`fake_api.dart`)를, `lib/core/auth`에 키체인 토큰 저장소를 둬요.
- `lib/shared`에 Riverpod 프로바이더, 라우터, 화면 공통 틀과 테마를 둬요.
- `lib/l10n/app_ko.arb`에서 화면 문구를 관리해요. 문구를 바꾸면 `flutter gen-l10n`으로 Dart 파일을 갱신해요.

## 사용자가 해야 할 목록

- iPhone에 설치할 때 Xcode에서 `ios/Runner.xcworkspace`를 열고 Runner의 서명 팀을 선택해요.
- Runner의 번들 ID는 `me.yeonhyuk.papercast`예요(서명 팀은 프로젝트에 설정됨). Google iOS OAuth 클라이언트도 같은 번들 ID로 만들어요.
- Google에서 해당 번들 ID의 iOS OAuth 클라이언트를 만들어요. 백엔드의 Google 허용 대상에 같은 클라이언트 ID를 등록하고, 로그인할 계정을 초대해요.
- `ios/Flutter/Secrets.xcconfig`를 만들고 아래 두 값을 Google에서 발급받은 값으로 채워요. Git은 이 파일을 무시해요.

  ```xcconfig
  PAPERCAST_GOOGLE_IOS_CLIENT_ID = <CLIENT_ID>
  PAPERCAST_GOOGLE_REVERSED_CLIENT_ID = <REVERSED_CLIENT_ID>
  ```

- 실제 계정으로 로그인할 빌드에는 같은 iOS 클라이언트 ID와 백엔드의 HTTPS 주소를 넘겨요.

  ```sh
  flutter run \
    --dart-define=PAPERCAST_GOOGLE_IOS_CLIENT_ID='<CLIENT_ID>' \
    --dart-define=PAPERCAST_API_BASE_URL='<HTTPS_API_URL>'
  ```
