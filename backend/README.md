# Papercast 백엔드 v0

Python 3.12 Lambda가 Google 로그인과 Papercast 세션, 기기 관리, 에피소드 조회·업로드, 재생 진행 상태 동기화를 처리해요. 클라우드는 완성된 파일과 메타데이터를 저장하고 조회해요. 클라이언트 계약은 [OpenAPI 3.1](openapi.yaml), 보관 규칙은 [데이터 모델](../docs/architecture/data-model.md)과 [보안](../docs/architecture/security.md)에 있어요.

## 코드와 로컬 검사

- `src/papercast_backend/handler.py`는 HTTP API v2 요청을 라우팅해요. `authorizer.py`는 보호된 경로에서 Papercast JWT와 사용자·기기·세션 상태를 검사해요.
- `auth.py`와 `tokens.py`는 Google ID 토큰을 확인하고 자체 토큰을 발급·회전해요. `devices.py`, `episodes.py`, `progress.py`, `worker_upload.py`가 각 기능을 처리하고, `storage.py`에서 DynamoDB 키와 S3 키를 만들어요.
- `tests/`는 moto로 DynamoDB, S3, KMS를 만들고 Google 검증기를 테스트용으로 교체해요. 계약 테스트는 18개 작업의 실제 Lambda 응답을 OpenAPI 스키마에 맞춰 검사해요.

```sh
cd backend
uv sync --locked
uv run ruff check .
uv run pytest -q
```

## 환경 변수

API Lambda와 authorizer는 같은 사용자 테이블과 서명 키를 사용해요. 리전과 AWS 자격 증명은 Lambda 환경과 실행 역할에서 가져와요.

| 변수 | 적용 대상 | 값 |
|---|---|---|
| `TABLE_NAME` | 공통 | DynamoDB 테이블 이름 |
| `JWT_KMS_KEY_ID` | 공통 | KMS `ECC_NIST_P256` / `SIGN_VERIFY` 키 ARN |
| `ISSUER` | 공통 | JWT 발급자 식별자. 환경별 HTTPS API 주소 사용 |
| `AUDIENCE` | 공통 | JWT 대상 식별자. 기본값 `papercast` |
| `BUCKET_NAME` | API | 버전 관리를 켠 비공개 S3 버킷 이름 |
| `GOOGLE_CLIENT_IDS` | API | 쉼표로 구분한 허용 Google OAuth 클라이언트 ID |
| `DEVICE_PEPPER_SSM_PARAMETER` / `DEVICE_PEPPER` | API | 기기 비밀의 HMAC-SHA256에 쓰는 서버 비밀. 32 UTF-8 바이트 이상 |

## Lambda 핸들러와 전달 경로

API 진입점은 `papercast_backend.handler.handler`이고, 보호된 경로의 authorizer는 `papercast_backend.authorizer.handler`예요.

| 경로 | 작업 ID | 함수 |
|---|---|---|
| `POST /auth/google` | `signInWithGoogle` | `auth.sign_in` |
| `POST /auth/refresh` | `refreshSession` | `auth.refresh` |
| `POST /auth/logout` | `logOut` | `auth.logout` |
| `POST /auth/device` | `authenticateWorkerDevice` | `auth.authenticate_device` |
| `GET /me` | `getProfile` | `auth.profile` |
| `GET /devices` | `listDevices` | `devices.list_devices` |
| `POST /devices` | `registerDevice` | `devices.register` |
| `DELETE /devices/{id}` | `revokeDevice` | `devices.revoke` |
| `GET /episodes` | `listEpisodes` | `episodes.list_episodes` |
| `GET /episodes/{id}` | `getEpisode` | `episodes.detail` |
| `GET /episodes/{id}/audio` | `getEpisodeAudioUrl` | `episodes.audio` |
| `GET /episodes/{id}/script` | `getEpisodeScriptUrl` | `episodes.script` |
| `GET /episodes/{id}/timings` | `getEpisodeTimingsUrl` | `episodes.timings` |
| `GET /episodes/{id}/progress` | `getListeningProgress` | `progress.read` |
| `PUT /episodes/{id}/progress` | `putListeningProgress` | `progress.write` |
| `PUT /worker/episodes/{id}` | `upsertWorkerEpisode` | `worker_upload.upsert` |
| `POST /worker/episodes/{id}/artifacts` | `signEpisodeArtifactUpload` | `worker_upload.sign` |
| `POST /worker/episodes/{id}/artifacts/{kind}/complete` | `completeEpisodeArtifactUpload` | `worker_upload.complete` |

인증이 필요한 경로는 OpenAPI의 `userAccess`·`workerAccess`에 표시돼 있어요. API Gateway는 authorizer가 거절한 요청에 기본 401을, 요청 한도를 넘긴 요청에 기본 429를 반환해요. Lambda에서 직접 반환하는 인증 오류와 다른 API 오류는 `ErrorEnvelope`를 써요. 429는 Gateway에서 처리하므로 애플리케이션 감사 항목이 없어요.

## 사용자가 해야 할 목록

1. **DynamoDB.** vibe-infra Terraform에 단일 테이블을 만들어요. 문자열 `PK`·`SK`와 `GSI1PK`·`GSI1SK`, `GSI2PK`·`GSI2SK`를 쓰는 희소 인덱스 `GSI1`·`GSI2` 및 TTL 속성 `ttl`을 설정해요. GSI 용도와 항목 키는 [데이터 모델](../docs/architecture/data-model.md#1-클라우드-dynamodb-테이블-하나)에 있어요.
2. **S3.** API Lambda와 같은 리전에 비공개 버킷을 만들고 공개 접근 차단, SSE-S3 기본 암호화, TLS 전용 버킷 정책, 버전 관리를 켜요. 사용자별 대기 키 접두사 `u/<user_id>/uploads/episodes/`에 완료 유효 기간 24시간보다 여유 있는 현재·이전 버전 수명주기와 삭제 마커 정리를 설정해요. 예를 들어 대기 객체 버전에는 2일을 적용할 수 있어요. 첫 로그인으로 사용자 ID가 발급되면 그 ID의 접두사를 규칙에 추가해요. 재생 중인 버전은 DynamoDB의 포인터로 결정되므로 공개용 키에는 현재·이전 버전을 일괄 만료하는 규칙을 두지 않아요. 필요한 브라우저 출처에만 CORS를 허용하고, 사용할 경우 `GET`·`PUT`, `Range`, `Content-Type`, `x-amz-checksum-sha256`과 관련 응답 헤더를 확인해요. [S3 수명주기 규칙 필터](https://docs.aws.amazon.com/AmazonS3/latest/userguide/intro-lifecycle-filters.html)
3. **KMS와 IAM.** ES256 JWT용 비대칭 KMS P-256 `SIGN_VERIFY` 키를 만들어요. API 역할에는 해당 키의 `kms:Sign`, authorizer 역할에는 `kms:Verify`를 부여해요. 두 역할은 테이블·로그 접근을 각각 필요한 범위로 제한해요. authorizer에는 `dynamodb:GetItem`, API에는 `GetItem`·`Query`와 트랜잭션에 포함되는 `ConditionCheckItem`·`PutItem`·`UpdateItem`·`DeleteItem`이 필요해요. API 역할의 S3 권한은 전용 버킷과 대기·공개 키에 좁혀요. 대기 객체 PUT·HEAD와 버전 단위 사본 읽기·삭제, 공개 키 쓰기와 `s3:GetObjectVersion`이 필요해요. 없는 대기 객체를 HEAD가 404로 구분할 수 있도록 전용 버킷에 `s3:ListBucket`을 부여해요. [DynamoDB 트랜잭션 IAM](https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/transaction-apis-iam.html)
4. **Lambda와 HTTP API.** 두 Python 3.12 Lambda를 배포하고 위 진입점과 환경 변수를 연결해요. [OpenAPI](openapi.yaml)의 18개 경로를 HTTP API payload v2.0으로 등록해요. 보호된 경로에 payload v2.0 Lambda REQUEST authorizer를 붙이고 simple responses를 켜요. 거절이 401로 전달되도록 identity source를 비워 두고, 기기 폐기가 다음 요청에 반영되도록 authorizer 캐시 TTL은 0으로 둬요. 기본 throttle과 `/auth/*`의 더 낮은 throttle을 정하고 로그에 인증 헤더·토큰을 기록하지 않도록 설정해요. [AWS HTTP API authorizer 설정](https://docs.aws.amazon.com/apigateway/latest/developerguide/http-api-lambda-authorizer.html)
5. **Google OAuth와 초대 목록.** 데스크톱·iOS 클라이언트 ID를 만들고 앱별 리디렉션 설정을 맞춘 뒤 허용 ID들을 `GOOGLE_CLIENT_IDS`에 넣어요. 테스트할 사용자는 소문자 이메일을 사용해 `PK=INVITE#<email>`, `SK=INVITE` 항목으로 등록해요. 로그인 Lambda에서 Google JWKS에 HTTPS로 접속할 수 있어야 해요.
6. **기기 비밀.** 암호학적으로 안전한 난수(UTF-8 32바이트 이상)로 pepper를 만들어 SSM SecureString에 보관해요. API Lambda에는 파라미터 **이름**만 환경 변수 `DEVICE_PEPPER_SSM_PARAMETER`로 넘기고, Lambda가 콜드 스타트 때 `ssm:GetParameter`(복호화 포함)로 읽어 프로세스 안에 캐시해요. Terraform은 값을 읽지 않아서 tfstate·plan 파일에 pepper가 남지 않아요. `DEVICE_PEPPER`(값 직접 전달)는 테스트·로컬용 대체이고 배포에서는 쓰지 않아요. 둘 다 있으면 SSM이 우선이에요. 파라미터를 고객 관리형 KMS 키로 암호화했다면 Terraform 변수 `device_pepper_kms_key_arn`을 넣어 `kms:Decrypt`를 줘요. pepper를 바꾸면 기존 일꾼 비밀을 인증할 수 없으므로 교체할 때 기기를 다시 등록하고, 이미 떠 있는 Lambda는 새 값을 읽도록 다시 배포해요. 일꾼마다 사용자 access로 `POST /devices`를 호출해 한 번 받은 비밀을 Mac 키체인에 저장해요.
7. **도메인과 패키징.** 인증서·HTTPS 도메인과 필요한 HTTP API CORS 출처를 연결해요. 대상 Lambda 아키텍처의 Linux용 Python 3.12 패키지를 만들고 잠금 파일의 런타임 의존성과 `papercast_backend` 패키지를 ZIP 루트에 넣어요. 배포 후 정상 로그인, 401·429 형태, S3 PUT 체크섬 검증과 Range GET, 기기 폐기를 실환경에서 확인해요.

## 배포 순서 (사용자가 할 일)

실제 AWS 변경은 vibe-infra Terraform(GitHub Actions)으로만 해요. 아래 값 중 `<…>`는 내 값으로 바꿔요. 리전은 `ap-northeast-2`예요.

1. **패키징** (Papercast 저장소 루트에서). arm64 ZIP이 `backend/dist/papercast-backend.zip`에 생겨요(git에 안 올라가요). 같은 리비전의 ZIP을 plan과 apply가 쓰도록 vibe-infra 쪽 Actions에서 빌드하거나 받아 와요.
   ```bash
   bash backend/scripts/package.sh
   ```
2. **pepper 넣기.** 값이 화면·셸 기록에 남지 않게 바로 SSM에 넣어요(32바이트 이상). Terraform은 이 값을 읽지 않고 이름만 Lambda에 넘겨요.
   ```bash
   aws ssm put-parameter --region ap-northeast-2 --type SecureString \
     --name /papercast/device-pepper --value "$(openssl rand -base64 48)"
   ```
3. **Terraform plan/apply.** [deploy/terraform/](deploy/terraform/README.md)의 `*.tf`와 `.terraform.lock.hcl`을 vibe-infra의 `sites/vibe-papercast-api/`에 복사하고, [terraform.tfvars.example](deploy/terraform/terraform.tfvars.example)를 참고해 변수(`bucket_name`, `google_client_ids`, `device_pepper_ssm_parameter_name=/papercast/device-pepper`, `lambda_zip_path`)를 채워요. PR의 plan을 읽어 보고 병합하면 apply가 돌아요. vibe-infra의 OIDC 배포 역할에 KMS·S3 버킷·API Gateway 로그/도메인·SSM 읽기 권한이 더 필요할 수 있어요(Terraform README 4번).
   ```bash
   # 로컬에서 문법만 확인하고 싶을 때 (AWS 접속 없음)
   cd backend/deploy/terraform && terraform init -backend=false && terraform validate
   ```
4. **초대 이메일 넣기.** Google 로그인할 이메일(소문자)을 DynamoDB에 직접 넣어요. 테이블 이름은 apply 출력 `table_name`이에요.
   ```bash
   aws dynamodb put-item --region ap-northeast-2 --table-name <table_name> \
     --item '{"PK":{"S":"INVITE#me@example.com"},"SK":{"S":"INVITE"}}'
   ```
5. **스모크 테스트.** `API`는 apply 출력 `api_base_url`이에요.
   ```bash
   API=<api_base_url>
   curl -si "$API/me" | head -1                      # 토큰 없음 → HTTP/2 401
   curl -si -X POST "$API/auth/google" -H 'content-type: application/json' \
     -d '{"id_token":"garbage"}' | head -1           # 잘못된 토큰 → 401 (초대 안 된 이메일은 403)
   ```
   로그인이 되는 앱(모바일 `--dart-define=PAPERCAST_API_BASE_URL=$API`)으로 첫 로그인을 하면 사용자 ID가 생겨요.
6. **사용자 ID를 수명주기 목록에 추가** (사용자마다 한 번, 새 사용자를 초대할 때마다). 미완료 업로드를 2일 뒤 지우는 S3 규칙이 사용자별이라서 필요해요.
   ```bash
   # 1) 사용자 ID 찾기: 이메일로 만든 프로필 항목에서 읽어요
   aws dynamodb query --region ap-northeast-2 --table-name <table_name> \
     --index-name GSI2 --key-condition-expression 'GSI2PK = :p AND GSI2SK = :e' \
     --expression-attribute-values '{":p":{"S":"USERS"},":e":{"S":"me@example.com"}}' \
     --query 'Items[0].user_id.S' --output text
   # 2) vibe-infra 스택 변수에 추가하고 PR → plan 검토 → 병합(apply)
   #    pending_upload_user_ids = ["<위에서 나온 사용자 ID>", ...]
   ```
   이 규칙이 없으면 끝내지 않은 업로드 객체가 지워지지 않고 남아요(비용만 늘고 동작에는 영향 없음). 사용자는 최대 999명이에요. 사용자가 크게 늘면 앱이 태그를 붙이는 방식으로 바꿔요(v0 범위 밖).
7. **정리해 둘 것.** Lambda arm64는 아직 Linux에서 실행해 보지 못했어요(macOS에서 같은 잠금 버전으로 import만 확인). 첫 배포 뒤 `/me`가 200으로 돌아오는지 꼭 봐요.
