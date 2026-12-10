# 백엔드 (AWS 서버리스)

전체 그림은 [overview](overview.md). API는 [api](api.md), 저장 구조는 [data-model](data-model.md), 감시는 [watchdog](../ops/watchdog.md), 배포 위치는 [deploy](../ops/deploy.md).

## v0 범위

- Google 로그인과 자체 토큰, 기기 등록·폐기, 에피소드 목록·상세, 재생 파일의 서명 URL, 재생 진행 상태 동기화, Mac 일꾼의 완성된 오디오·대본·줄별 시각 파일 업로드를 포함해요. 타입은 [OpenAPI 계약](../../backend/openapi.yaml)에 있어요.
- 큐·추천·PDF 업로드, 설정·프롬프트·RSS, 다시 만들기·평점, 운영자 API와 등급·사용량 API, 워치독·하트비트, 서버가 관리하는 파이프라인은 이후 범위예요.

### 구현 상태

Python 3.12 Lambda의 v0 작업 18개를 `backend/`에 구현했어요. moto로 DynamoDB·S3·KMS를 구성해 로컬에서 테스트하고 OpenAPI 응답을 검사해요. 실환경 검증에는 [백엔드 README의 사용자 작업](../../backend/README.md#사용자가-해야-할-목록)이 필요해요.

## 1. EC2 vs 서버리스

| | EC2 (예: t4g.small) | 서버리스 (Lambda + API Gateway + DynamoDB) |
|---|---|---|
| 월 비용 | 약 $12~ + 디스크·IP | 사용량이 적어서 **거의 0~수 달러** |
| 운영 | OS 업데이트, 프로세스 관리, 보안 패치 | 없음 |
| 기존 인프라 | vibe-infra에 모듈 없음 | **vibe-infra에 이미 있음** (`sites/vibe-museum-ideas`: API Gateway + Lambda + DynamoDB + SES) |
| 맞는 경우 | 오래 도는 작업, 웹소켓 | 요청이 띄엄띄엄 오는 지금 경우 |

**추천: 서버리스.** 클라우드 쪽 일은 "목록 저장·조회, 파일 주소 발급" 정도라 가벼워요. vibe-infra의 원칙("백엔드는 가급적 서버리스")과도 맞아요. 나중에 오래 도는 일이 생기면 그때 EC2나 컨테이너를 붙여요.

결정 기록: [ADR 0004](../adr/0004-aws-serverless-backend.md). Lambda는 일꾼과 같은 **Python**으로 써서 데이터 모델 코드를 같이 써요.

## 2. 로그인과 토큰

2026-12-06: 여러 사용자에게 나눠 줄 수 있게 **Google 로그인 위에 자체 토큰**을 얹어요([ADR 0008](../adr/0008-multi-user-and-own-tokens.md)). 자세히는 [security](security.md) 4절.

- 데스크톱(GPUI): 시스템 브라우저 + `127.0.0.1` 루프백 OAuth(PKCE, Google "데스크톱 앱" 클라이언트). iPhone(Flutter): `google_sign_in`, iOS 클라이언트 ID.
- 앱이 받은 Google ID 토큰을 `POST /auth/google`로 한 번 보내면, 백엔드가 검증(서명·`aud`·만료·`email_verified`)하고 **초대 목록**([ADR 0005](../adr/0005-google-login.md)의 허용 목록)을 확인한 뒤 자체 access(15분) + refresh(30일, 회전)를 줘요.
- Lambda authorizer는 자체 JWT(KMS 비대칭 키 서명)만 검증해요. Cognito는 아직 안 써요.
- Mac 일꾼은 **기기 등록**으로 받은 기기 비밀(키체인)로 짧은 기기 access를 받아요. 기기는 설정에서 폐기할 수 있어요.
- warehouse-tycoon의 Google Cloud 프로젝트에 데스크톱·iOS 클라이언트 ID를 추가해요.

## 3. 워치독 (2시간마다)

EventBridge Scheduler가 2시간마다 워치독 Lambda를 깨워, 일꾼 하트비트와 예정된 작업 진행을 보고 늦었으면 휴대폰에 알려요. 자세한 규칙은 [ops/watchdog](../ops/watchdog.md).

## 4. 비용 감 (월, 하루 4편 기준)

- S3: 오디오 편당 20~30MB × 120편 ≈ 3GB → 1달러 미만
- CloudFront 전송: 혼자 듣는 양이면 무료 구간 안
- Lambda·API Gateway·DynamoDB: 무료 구간 수준
- 클라우드 TTS를 쓰면 한 편 수백 원~천 원 추가 ([audio-script-tts](../research/audio-script-tts.md))
- EventBridge Scheduler(하루 12번) + 워치독 Lambda: 무료 구간 안

## 5. 누가 무엇을 내나, 공개 가입 때 필요한 장치

가입(2026-12-06 확정): **누구나 Google로 가입**, 회원 등급 Free / Plus / Pro는 운영자가 수동 부여(결제 없음). 아래 장치 중 저장 한도·보관 기간·기기 수·하루 편수는 **등급마다 값이 달라요**([membership](../product/membership.md) 2절).

**AI 사용량은 운영자 부담이 아니에요.** 리뷰·대본·랭킹(Claude·Codex)과 오디오(NotebookLM·로컬 TTS)는 **각 사용자 Mac에서 그 사용자 본인의 구독·계정**으로 돌아요. 클라우드는 LLM을 부르지 않아요. 클라우드 TTS를 쓰면 그 API 키도 사용자 것(Mac 키체인)이에요.

운영자가 내는 것은 클라우드뿐이에요.

| 운영자 비용 | 커지는 원인 | 막는 장치 (공개 가입 시 필요) |
|---|---|---|
| S3 저장 | 오디오(편당 20~30MB), PDF, 업로드 | **등급별 저장 한도**(Free 1GB·Plus 5GB·Pro 20GB, 제안), **등급별 보관 기간**(예: 다 들은 오디오 Free 30일·Plus 90일 뒤 삭제 — 리뷰·대본 글은 남김, PDF는 결과가 끝나면 30일 뒤 삭제), 업로드 크기(50MB)·형식(PDF만) 제한 |
| CloudFront·S3 전송 | 스트리밍·다운로드·RSS | 짧은 서명 URL, 사용자별 하루 서명 URL·전송량 한도, 같은 에피소드 다시 받기 줄이기(iPhone 캐시) |
| API (API Gateway·Lambda·DynamoDB) | 잦은 폴링, 스크립트 남용 | 경로별 throttle, 사용자·기기별 요청 한도, 클라이언트 폴링 간격 최소값 |
| 계정 남용 | 가입만 많이 함 | 등급별 하루 오디오 편수(Free 1편)·등록 기기 수, 운영자 정지, 오래 안 쓴 계정(예: 180일) 데이터 정리 안내 후 삭제, 필요하면 WAF·가입 속도 제한 |
| 예상 못 한 증가 | — | AWS Budgets 알람(월 금액), 운영자 회원 관리의 사용량 보기, **새 가입 막기 스위치** ([membership](../product/membership.md) 4절) |

이 값들은 모두 제안이에요. 보안 쪽 한도는 [security](security.md) 4.8, 데이터 항목은 [data-model](data-model.md)의 `Usage`·`Profile`.
공개 가입을 열 때는 이용 약관·개인정보 고지(운영자가 데이터를 볼 수 있다는 점 포함, [security](security.md) 7절)도 필요해요.

