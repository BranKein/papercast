# Papercast iPhone 앱

Flutter 3.47.7과 Dart 3.13.5로 만든 듣기 전용 v0의 뼈대예요. 첫 실행은 로그인 화면으로 시작해요.

## 실행과 확인

```sh
cd mobile
flutter pub get
flutter run --dart-define=PAPERCAST_MOCK=true
flutter analyze
flutter test
flutter build ios --simulator --debug --no-codesign
```

현재는 로그인, 에피소드, 재생 화면의 제목만 표시해요. 목업 데이터는 T2에서 추가해요.

## 구조

- `lib/core`에 실행 설정을 둬요.
- `lib/features`에 로그인, 에피소드 목록, 재생 화면을 각각 둬요.
- `lib/shared`에 Riverpod 프로바이더, 라우터, 화면 공통 틀과 테마를 둬요.
- `lib/l10n/app_ko.arb`에서 화면 문구를 관리해요. 문구를 바꾸면 `flutter gen-l10n`으로 Dart 파일을 갱신해요.

## 사용자가 해야 할 목록

- iPhone에 설치할 때 Xcode에서 `ios/Runner.xcworkspace`를 열고 Runner의 서명 팀을 선택해요.
- Runner의 기본 번들 ID `com.papercast.papercast`를 확인해요. 변경하면 Google OAuth에도 동일한 번들 ID를 등록해요.
- Google에서 해당 번들 ID의 iOS OAuth 클라이언트를 만든 뒤 `--dart-define=PAPERCAST_GOOGLE_IOS_CLIENT_ID=<iOS 클라이언트 ID>`를 넘겨요. [Info.plist](ios/Runner/Info.plist)의 `CFBundleURLTypes` → `CFBundleURLSchemes`에도 발급받은 reversed-client-id를 등록해요.
- 백엔드 연결에 사용할 HTTPS 주소를 `--dart-define=PAPERCAST_API_BASE_URL=<API 주소>`로 넘겨요.
