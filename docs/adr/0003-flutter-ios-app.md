# 0003. 휴대폰 앱은 Flutter, iPhone만

- 상태: 확정
- 날짜: 2026-12-05

## 맥락

휴대폰에서 백그라운드로 듣고 대본을 보고 큐를 조금 만질 앱이 필요해요. 처음엔 Expo(React Native)를 제안했어요.

## 결정

**Flutter**로 만들고 **지금은 iOS만** 지원해요. `~/IdeaProjects/yometeku`의 구조와 스택(riverpod, go_router, drift, freezed)을 따라요.

## 이유

사용자가 이미 Flutter 앱을 만들어 봐서 패턴·도구를 재사용할 수 있음.

## 대가

앱 푸시(APNs)는 유료 Apple Developer 계정이 필요 → 처음엔 ntfy로 알림.

## 자세히

[mobile-app](../architecture/mobile-app.md)
