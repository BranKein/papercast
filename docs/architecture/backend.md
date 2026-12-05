# 백엔드 (AWS 서버리스)

전체 그림은 [overview](overview.md). API는 [api](api.md), 저장 구조는 [data-model](data-model.md), 감시는 [watchdog](../ops/watchdog.md), 배포 위치는 [deploy](../ops/deploy.md).

## 1. EC2 vs 서버리스

| | EC2 (예: t4g.small) | 서버리스 (Lambda + API Gateway + DynamoDB) |
|---|---|---|
| 월 비용 | 약 $12~ + 디스크·IP | 사용량이 적어서 **거의 0~수 달러** |
| 운영 | OS 업데이트, 프로세스 관리, 보안 패치 | 없음 |
| 기존 인프라 | vibe-infra에 모듈 없음 | **vibe-infra에 이미 있음** (`sites/vibe-museum-ideas`: API Gateway + Lambda + DynamoDB + SES) |
| 맞는 경우 | 오래 도는 작업, 웹소켓 | 요청이 띄엄띄엄 오는 지금 경우 |

**추천: 서버리스.** 클라우드 쪽 일은 "목록 저장·조회, 파일 주소 발급" 정도라 가벼워요. vibe-infra의 원칙("백엔드는 가급적 서버리스")과도 맞아요. 나중에 오래 도는 일이 생기면 그때 EC2나 컨테이너를 붙여요.

결정 기록: [ADR 0004](../adr/0004-aws-serverless-backend.md). Lambda는 일꾼과 같은 **Python**으로 써서 데이터 모델 코드를 같이 써요.

## 2. 로그인 (Google)

- 데스크톱 앱·iPhone 앱(나중엔 웹): Google 로그인으로 **ID 토큰**을 받아요.
  - 데스크톱(GPUI): 시스템 브라우저를 열고 `127.0.0.1` 임시 포트로 돌려받는 OAuth 루프백 + PKCE (Google "데스크톱 앱" 클라이언트). 새로 고침 토큰은 macOS 키체인에.
  - iPhone(Flutter): `google_sign_in` 패키지, iOS 클라이언트 ID.
- API: Lambda authorizer가 Google 공개키로 토큰을 검증하고, **허용 이메일 목록**(처음엔 나 한 명)에 있는지 확인해요.
  - Cognito까지 쓸 필요는 없어요. 사용자가 늘면 그때 붙여요.
- warehouse-tycoon에서 이미 Google OAuth 클라이언트를 만들고 동의 화면을 게시한 경험이 있어서, 같은 Google Cloud 프로젝트에 **데스크톱 클라이언트 ID와 iOS 클라이언트 ID**(웹은 나중에)를 추가하면 돼요.
- Mac 일꾼은 사람 로그인 대신 **일꾼 전용 토큰**(SSM에 저장, Mac에서는 키체인)으로 인증해요.

결정 기록: [ADR 0005](../adr/0005-google-login.md).

## 3. 워치독 (2시간마다)

EventBridge Scheduler가 2시간마다 워치독 Lambda를 깨워, 일꾼 하트비트와 예정된 작업 진행을 보고 늦었으면 휴대폰에 알려요. 자세한 규칙은 [ops/watchdog](../ops/watchdog.md).

## 4. 비용 감 (월, 하루 4편 기준)

- S3: 오디오 편당 20~30MB × 120편 ≈ 3GB → 1달러 미만
- CloudFront 전송: 혼자 듣는 양이면 무료 구간 안
- Lambda·API Gateway·DynamoDB: 무료 구간 수준
- 클라우드 TTS를 쓰면 한 편 수백 원~천 원 추가 ([audio-script-tts](../research/audio-script-tts.md))
- EventBridge Scheduler(하루 12번) + 워치독 Lambda: 무료 구간 안
