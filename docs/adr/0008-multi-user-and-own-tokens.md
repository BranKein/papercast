# 0008. 여러 사용자 구조와 Google 로그인 위의 자체 토큰

- 상태: 확정 (방향). 토큰 수명 등 값은 제안. 가입 방식(초대 목록만)은 [0014](0014-open-signup-and-tiers.md)로 바뀜
- 날짜: 2026-12-06
- 일부 대체: [0005](0005-google-login.md) (Google ID 토큰을 API마다 쓰는 부분)

## 맥락

지금은 혼자 쓰지만 나중에 다른 사람에게 나눠 줘도 되는 구조를 원함(2026-12-06). 0005는 모든 API 요청에 Google ID 토큰을 쓰고 허용 이메일 하나만 봤어요. 일꾼 토큰도 하나뿐이라 폐기·기기 구분이 없었어요.

## 결정

- 모든 사용자 데이터는 `USER#<user_id>`(DynamoDB)·`u/<user_id>/`(S3) 아래, `user_id`는 토큰에서만.
- Google ID 토큰은 `/auth/google`에서 한 번 확인 → 백엔드가 자체 access(15분, JWT, KMS 서명) + refresh(30일, 회전) 발급.
- 일꾼은 **기기 등록**(데스크톱 앱이 요청, 기기 비밀은 키체인) → 짧은 기기 access(`/worker/*`만). 기기마다 폐기 가능.
- 업로드는 서버가 키를 정한 짧은 서명 URL + 해시 확인. RSS 토큰 폐기, 감사 로그, 요청 한도.
- 0005의 허용 이메일 목록은 **가입 초대 목록**으로 남김.

## 이유

사용자 요청. 기기·세션을 따로 끊을 수 있고, 사용자 간 분리를 저장소 계층 한 곳에서 강제할 수 있음. Cognito 없이도 필요한 기능이 작음.

## 대가

토큰 발급·회전·재사용 감지 코드를 직접 짜야 함(테스트 필수). KMS 키 비용(월 약 $1).

## 자세히

[architecture/security](../architecture/security.md), [architecture/overview](../architecture/overview.md) 4절
