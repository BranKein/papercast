# 0005. 로그인은 Google ID 토큰 + 허용 이메일 목록

- 상태: 일부 대체됨 → [0008](0008-multi-user-and-own-tokens.md) (허용 목록은 가입 초대 목록으로 남음)
- 날짜: 2026-12-05

## 맥락

혼자 쓰는 서비스지만 API가 인터넷에 열려 있어서 인증이 필요해요.

## 결정

클라이언트(데스크톱·iPhone)는 Google 로그인으로 ID 토큰을 받고, Lambda authorizer가 검증 + **허용 이메일 목록** 확인. Cognito는 안 써요. 일꾼은 전용 토큰.

## 이유

설정이 가장 적음. warehouse-tycoon에서 쓴 Google Cloud 프로젝트를 재사용.

## 대가

사용자가 늘면 Cognito 등으로 다시 봐야 함.

## 자세히

[backend](../architecture/backend.md)
