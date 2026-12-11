# Papercast 백엔드 v0 Terraform

서울 리전(`ap-northeast-2`)의 HTTP API, API·authorizer Lambda, DynamoDB, S3, JWT 서명용 KMS 키를 구성해요. 이 폴더의 Terraform 파일과 제공자 잠금 파일을 비공개 vibe-infra 저장소의 `sites/vibe-papercast-api/`에 복사해요. 원격 상태의 키는 `sites/vibe-papercast-api.tfstate`예요. 상태 버킷 이름은 vibe-infra 워크플로가 `TF_STATE_BUCKET`으로 전달해요.

## 배포 순서

1. Google OAuth 클라이언트 ID를 준비하고 서울 리전의 SSM SecureString에 기기 pepper를 저장해요. pepper는 암호학적으로 안전한 난수로 만들고 UTF-8 기준 32바이트 이상으로 설정해요. 커스텀 도메인을 쓸 경우 같은 리전에서 해당 이름의 ACM 인증서를 발급·검증해요.
2. Papercast에서 `bash backend/scripts/package.sh`로 `backend/dist/papercast-backend.zip`을 만들어요. Python 3.12용 잠금 파일의 런타임 패키지를 Linux arm64 manylinux 휠로 담아요. Graviton은 GB·초 단가가 낮아요. 두 Lambda가 같은 ZIP을 사용해요.
3. [변수 예제](terraform.tfvars.example)를 참고해 vibe-infra의 Actions에서 값을 공급해요. plan과 apply 작업 시작 전에 동일한 Papercast 리비전에서 ZIP을 빌드하거나 동일한 빌드 산출물을 받아 `lambda_zip_path`에 둬요. 상대 경로는 이 스택 폴더를 기준으로 해요. SHA-256이 달라지면 Terraform이 함수 코드를 갱신해요.
4. vibe-infra의 GitHub Actions에서 PR의 plan을 검토한 뒤 사용자가 병합하면 apply가 실행돼요. 기존 OIDC 배포 역할은 이 스택에 필요한 KMS 키·별칭, S3 버킷, API Gateway 액세스 로그 그룹·로그 전달 설정, 선택한 경우 API Gateway 커스텀 도메인 권한을 추가로 갖춰야 해요. Terraform은 SSM 값을 읽지 않으므로 plan·apply 역할에 SSM 읽기 권한은 필요 없어요.
5. 커스텀 도메인을 설정했다면 `domain_target`으로 DNS 레코드를 연결해요. DynamoDB에 초대 항목(`PK=INVITE#<소문자 이메일>`, `SK=INVITE`)을 등록하고 로그인, 401·429, 서명된 S3 PUT과 Range GET, 기기 폐기를 확인해요. 첫 로그인에서 받은 사용자 ID를 대기 업로드 정리 목록에 추가해요.

이 초안의 범위에는 DNS(Cloudflare 포함), ACM 인증서 발급, GitHub Actions 구성, SSM 파라미터 생성과 초대 항목 생성이 빠져 있어요.

## 변수

| 필수 변수 | 값 |
|---|---|
| `lambda_zip_path` | plan·apply 러너에서 읽을 수 있는 ZIP 경로 |
| `bucket_name` | 전역에서 유일한 비공개 파일 버킷 이름 |
| `device_pepper_ssm_parameter_name` | 기존 SecureString 파라미터 이름(`/`로 시작, 값은 읽지 않음) |
| `google_client_ids` | 허용할 Google OAuth 클라이언트 ID 목록 |

선택 변수는 `device_pepper_kms_key_arn`, `pending_upload_user_ids`, `cors_allowed_origins`, `domain_name`과 `certificate_arn`이에요. 사용자·CORS 출처 목록의 기본값은 빈 목록이에요. `domain_name`과 `certificate_arn`이 모두 있으면 `api_base_url`과 JWT의 `ISSUER`가 커스텀 HTTPS 주소를 사용해요. 기본 발급자는 API Gateway의 HTTPS 주소예요. 발급자가 바뀌면 기존 access token을 다시 발급받아야 해요. `variables.tf`에서 JWT audience, DynamoDB 삭제 보호, Lambda 메모리·시간 제한, 로그 보존 기간, 일반·인증 경로별 요청 한도를 조정할 수 있어요.

## 대기 업로드 정리

S3 수명주기의 접두사 필터는 키 중간에 와일드카드를 쓸 수 없어요. `pending_upload_user_ids`의 ID마다 `u/<user_id>/uploads/episodes/` 규칙을 만들어요. 현재 버전은 생성 후 2일, 이전 버전은 이전 버전이 된 뒤 2일이 지나면 만료 대상이 돼요. 남은 객체 버전이 없고 삭제 마커가 만료 기간을 충족하면 S3가 마커도 자동 정리해요. 미완료 멀티파트는 사용자별 규칙과 버킷 공통 규칙에서 1일 뒤 중단해요. 완성된 `u/<user_id>/episodes/` 객체 버전은 만료 규칙의 범위 밖이에요. [S3 수명주기 예제](https://docs.aws.amazon.com/AmazonS3/latest/userguide/lifecycle-configuration-examples.html)

신규 사용자를 추가할 때 목록을 갱신해야 해요. S3 버킷당 1,000개 제한 중 공통 정리에 하나를 쓰므로 이 구성의 최대 인원은 999명이에요. 사용자 수가 늘면 애플리케이션이 대기 객체에 태그를 붙이고 태그 기반 수명주기를 적용하는 방식을 검토할 수 있어요.

## 비밀과 권한

Terraform은 SSM 파라미터 **이름**만 API Lambda의 `DEVICE_PEPPER_SSM_PARAMETER`로 넘기고 값은 읽지 않아요. 그래서 pepper가 Terraform 상태·plan 파일에 남지 않아요. Lambda가 콜드 스타트 때 `ssm:GetParameter`(복호화)로 읽어 프로세스 안에 캐시해요. API 역할에는 그 파라미터 하나에 대한 `ssm:GetParameter`만 있고, 고객 관리형 KMS 키를 쓰면 `device_pepper_kms_key_arn`으로 `kms:Decrypt`를 줘요. 기본 `aws/ssm` 키는 추가 권한이 필요 없어요. pepper를 바꾸면 이미 실행 중인 Lambda는 옛 값을 캐시하므로 함수를 다시 배포(또는 설정 갱신)해요.

실행 역할의 ARN 와일드카드는 배포 뒤 생성되는 Lambda 로그 스트림과 사용자별 S3 객체 경로에 사용해요. S3의 TLS 강제 정책은 버킷과 그 안의 모든 객체에 적용해요. API Lambda의 호출 권한은 해당 API의 `$default` 스테이지에, authorizer 호출 권한은 해당 authorizer ARN에 한정해요. 액세스 로그에는 요청 ID, 경로, 상태, 지연 시간, IP만 기록해요.
