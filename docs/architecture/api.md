# API

## v0 범위

[OpenAPI 3.1 계약](../../backend/openapi.yaml)이 Mac 일꾼·데스크톱(Rust)과 iPhone(Flutter)이 공유하는 듣기 전용 v0 API의 타입 원본이에요. Google 로그인과 자체 토큰, 기기 등록·폐기, 에피소드 목록·상세, 오디오·대본·줄별 시각 파일의 서명 GET URL, 재생 진행 상태 조회·갱신, Mac 일꾼의 에피소드 업로드를 포함해요.

v0의 Google 로그인은 초대 목록을 확인해요. 공개 가입은 [ADR 0014](../adr/0014-open-signup-and-tiers.md)에 있어요.

재생 진행 상태는 [로컬 CLI 계약](cli.md#progress)의 `position_s`를 써요. 이전 클라우드 초안의 이름은 `position_sec`예요. `PUT /episodes/{id}/progress`는 더 오래된 기록을 받으면 HTTP 200으로 `applied: false`와 저장된 기록을 반환해요. 시각이 같으면 로컬 CLI처럼 새 입력을 반영해요.

### 미정

- 에피소드 ID를 로컬 항목 ID에서 가져올지, 별도로 발급할지와 허용 문자·길이.
- 사용자 프로필·기기 응답의 세부 필드와 로그아웃 시 사용 중인 세션 계열을 식별하는 방법. 재생 진행 상태의 `device_id`에 등록 기기 ID와 기존 로컬 UUID 중 어느 것을 쓸지도 미정이에요.
- 일꾼 업로드의 경로·HTTP 상태 코드와 완료에 쓰는 `upload_id`는 계약 초안의 제안이에요. 같은 에피소드에 서로 다른 파일을 다시 올릴 때 어느 업로드를 공개할지, 대기 객체와 만료된 업로드를 어떻게 정리할지는 미정이에요.
- 오디오·대본·줄별 시각 파일의 개별 최대 크기와 허용 MIME 변형. 초안은 `audio/mp4`, `text/markdown`, `application/json`을 제안해요. SHA-256은 전체 파일 바이트를 대상으로 하고, JSON의 소문자 16진수 인코딩은 제안이에요. 서명 PUT의 체크섬 헤더 값은 서버가 돌려줘요. 스트리밍과 다운로드 모드의 세부 HTTP 동작은 미정이에요.
- 목록의 정렬, 페이지 크기 기본값·상한, 요청 한도의 수치·시간 창. 초안의 `cursor`·`limit`·`next_cursor`, 선택적 요청 ID와 요청 한도 헤더는 제안이에요.
- 주요 응답의 세부 JSON 형태와 오류 코드 목록. 초안은 재생 기록이 없는 에피소드에 `progress: null`을, 공통 오류에 [CLI의 오류 형식](cli.md#2-출력-모양---json)을 제안해요.
- 미정: 재사용 감지 알림 채널. v0는 세션 계열을 폐기하고 DynamoDB 감사 항목과 구조화 로그를 남겨요.

### 제안 (v0 구현값)

- 사용자·세션 계열·등록 기기·업로드 ID는 서버에서 UUIDv4로 발급해요. 에피소드 ID는 일꾼이 로컬 항목 ID를 재사용해요. UTF-8 512바이트까지의 단일 경로 조각이며 슬래시·역슬래시·제어 문자와 단독 `.`·`..`를 거절해요. 재생 진행의 `device_id`는 클라이언트가 제공하는 식별자로 기존 로컬 ID도 받아요. 소유권은 access JWT의 `sub`로 확인해요.
- Google ID 토큰은 로그인 Lambda에서 Google JWKS로 RS256 서명을 확인해요. 허용된 `aud`와 `iss`, 만료, 검증된 이메일, 그리고 `azp`가 있을 때 허용 클라이언트인지 검사해요. 이메일은 소문자로 바꿔 로그인마다 초대 목록을 확인하고 Google `sub`로 기존 사용자를 찾아요. 프로필은 최초 가입 시 이름과 이메일을 기록하고 상태를 `active`로 시작해요.
- 자체 access JWT는 KMS P-256 키의 ES256 서명으로 발급하고 `iss`·`aud`·`sub`·`scope`·`iat`·`exp`와 사용자 토큰의 `sid` 또는 일꾼 토큰의 `device_id`를 담아요. 기본 `aud`는 `papercast`예요. access는 15분, refresh는 발급·회전 시점부터 30일이에요. refresh는 32바이트 난수의 SHA-256만 보관하며 회전 전 토큰의 원래 만료 시각까지 재사용을 찾을 수 있어요. 회전, 재사용에 따른 폐기, 로그아웃은 해당 세션 계열 단위로 처리해요.
- iPhone 한 대를 현재 세션 계열에 묶고 중복 바인딩에 409를 반환해요. iPhone의 마지막 연결 시각은 등록 때, 일꾼의 마지막 연결 시각은 기기 access 발급 때 기록해요. 기기 비밀은 32바이트 난수예요. API Lambda의 `DEVICE_PEPPER`로 HMAC-SHA256 해시를 만들고 해시로 기기를 찾아 상수 시간 비교로 확인해요. authorizer는 일꾼 기기·사용자 세션 계열과 계정 상태를 요청마다 읽어 폐기나 정지를 반영해요.
- 업로드 상한은 오디오 256 MiB, 대본 2 MiB, 줄별 시각 4 MiB예요. MIME은 작업 순서대로 `audio/mp4`, `text/markdown`, `application/json`을 허용해요. 10분 PUT은 콘텐츠 유형·길이·Base64 체크섬을 묶고 24시간 이내에 완료할 수 있어요. 대기 키는 `u/<user_id>/uploads/episodes/<upload_id>/<filename>`이며, S3에서 검증한 버전만 `u/<user_id>/episodes/<episode_id>/<filename>`에 복사해요. DynamoDB에 기록한 그 버전으로 15분 GET을 발급하고, 같은 파일 종류는 가장 마지막에 완료 기록을 반영한 업로드가 공개돼요. 이미 완료한 `upload_id`를 다시 보내면 204를 반환해요. `stream`은 S3 Range GET을 이용하고, `download`는 `Content-Disposition: attachment`를 지정해요.
- 진행 상태는 에피소드 레코드에 저장해요. UTC 마이크로초 단위로 시각을 정규화해 조건부 갱신하고, 더 오래된 요청에는 저장된 값을 돌려줘요. 기기·에피소드 목록은 각 ID의 오름차순으로 반환해요. 기기 목록에 폐기한 기기가 포함되며, 에피소드는 검증된 오디오가 있어야 표시돼요. 페이지 크기는 기본 50개·최대 100개이고 목록별 커서를 사용해요. JSON 요청 본문 상한은 64 KiB예요.
- 감사 항목은 `USER#<id>` / `AUDIT#<UTC 시각>#<UUID>`에 종류, 필요한 기기·세션·에피소드 식별자, IP 대역(IPv4 /24, IPv6 /48)과 365일 TTL을 기록해요. 다운로드 URL 발급은 사용자별 하루 단위로 합산해요. 토큰 원문과 서명 URL은 감사 항목에 담지 않아요.
- 애플리케이션에서 쓰는 오류 코드는 `invalid_request`, `unauthorized`, `not_invited`, `sign_in_forbidden`, `not_found`, `session_unavailable`, `checksum_mismatch`, `identity_unavailable`, `internal_error`예요. authorizer의 거절과 Gateway throttle에는 Gateway 기본 401·429가 전달돼요.

## 장기 API 초안

인증은 백엔드가 발급한 자체 토큰이에요. Google ID 토큰은 `/auth/google`에서 한 번만 써요([security](security.md) 4.1). 사용자 API는 **사용자 access**(`scope=user`), 일꾼 API는 **기기 access**(`scope=worker`)로만 불러요. 모든 데이터는 토큰의 사용자 것만 보이고, 남의 ID는 404예요. 저장 구조는 [data-model](data-model.md).

```
# 인증·기기 (security.md 4)
POST   /auth/google                       {id_token} → {access(15분), refresh(30일)}. 초대 목록 확인
POST   /auth/refresh                      {refresh} → 새 쌍 (회전, 재사용 감지 시 그 계열 전부 끊기)
POST   /auth/logout                       지금 세션 끊기
POST   /auth/sessions/revoke-all          모든 세션 끊기 (v0 아님)
POST   /auth/device                       {device_id, device_secret} → 기기 access(15분, /worker/* 만)
GET    /me                                프로필. 등급과 한도, 오늘 편수, 저장 용량은 v0 아님
GET    /devices                           기기 목록 (이름, 종류, 마지막 연결, 상태)
POST   /devices                           {name, kind: worker|iphone} → worker면 {device_id, device_secret(한 번만)}, iphone이면 지금 세션을 기기에 묶음
DELETE /devices/{id}                      폐기 (잡고 있던 작업을 풀어 주는 동작은 v0 아님)
GET    /audit?before=                     보안 기록 (v0 아님)

# 추천 (v0 아님)
GET    /recommendations?strategy=&q=      추천 목록
POST   /recommendations/{id}/hide         관심 없음(숨김, negative 신호)

# 큐 (v0 아님, 항목 = 논문 하나 + 목표 단계)
GET    /queue                             항목 목록 (단계별 상태 포함)
POST   /queue                             추가 {arxiv|doi|url|recId|uploadId, target?, tier?, note?}  target 없으면 설정 default_target
PATCH  /queue/{id}                        {position, tier, now, target}  target을 올리면 남은 단계만 다시 대기
POST   /queue/{id}/retry                  실패 단계 다시 {stage, engine?}  engine을 주면 그 엔진으로 한 번
DELETE /queue/{id}
POST   /uploads/pdf                       {size, sha256} → 서명 URL (50MB, application/pdf) → 업로드 후 POST /queue {uploadId}

# 결과
GET    /items/{id}/review                 리뷰 마크다운 서명 URL (리뷰만 목표인 항목도, v0 아님)
GET    /items/{id}/script                 큐 항목의 대본 서명 URL (v0 아님)
GET    /episodes, /episodes/{id}          에피소드, 대본 서명 URL (장기 초안의 형태. v0는 위 계약 참고)
GET    /episodes/{id}/audio?mode=stream|download   오디오 서명 GET URL(15분) + sha256·크기 (security.md 4.6a)
POST   /episodes/{id}/progress            재생 위치의 이전 초안 (v0 아님; 평점은 없음)
POST   /episodes/{id}/regenerate          다른 프롬프트 버전·엔진으로 다시 만들기 {prompt_overrides, engine_overrides} → 큐에 추가 (v0 아님)

# RSS (v0 아님)
GET    /feed/{token}.xml                  개인 팟캐스트 RSS
GET    /feed/{token}/audio/{episode_id}   → 짧은 서명 URL로 넘겨 줌
POST   /feed/rotate                       새 RSS 주소 (옛 것 무효)

# 설정 (v0 아님)
GET    /settings | PUT /settings          키워드·주기·오디오·워치독·engines·engine_limits·default_target·items_per_tick

# 프롬프트 (v0 아님, prompts.md)
GET    /prompts                           종류별 현재 버전·지정 버전 요약
GET    /prompts/{kind}/versions           버전 기록 (메모, 시각, 에피소드 수)
GET    /prompts/{kind}/versions/{v}       본문
POST   /prompts/{kind}/versions           새 버전 {body, note, base_version, activate} — 자리·크기 검사, base_version 다르면 409
PUT    /prompts/{kind}/active             현재 버전 바꾸기(되돌리기) {version}

# 서버가 관리하는 일꾼 작업 (v0 아님, 기기 access)
POST   /worker/claim                      {item_id?, until?, engines: {claude: {state, remaining_pct}, codex: …}} → 다음 Job (이미 된 단계는 건너뜀, 조건부 쓰기로 한 기기만). item_id는 수동 실행. **오디오 단계**를 줄 때만 등급의 하루 오디오 편수를 검사: 그날 올라간 오디오 + 지금 생성 중인 오디오 작업 ≥ 한도면 오디오 Job 없이 {stop_reason: daily_limit, resets_at}. 리뷰·대본 Job은 한도와 상관없이 줌
POST   /worker/jobs/{id}/status           단계 보고 {state, pct, error?, engine_used?, stop_reason?(user|usage_low)}
POST   /worker/jobs/{id}/artifacts        {kind, sha256, size, content_type} → 서명 URL (키는 서버가 정함)
POST   /worker/jobs/{id}/artifacts/{kind}/complete   업로드 확인 → 해시·크기 맞으면 반영. kind=audio면 그날 episodes_uploaded +1
PUT    /worker/recommendations            추천 후보 일괄 갱신
GET    /worker/prompts                    이번 실행에 쓸 종류별 버전·본문·sha256
GET    /worker/settings                   engines·남은 사용량 기준·items_per_tick 등 일꾼에 필요한 설정
POST   /worker/heartbeat                  살아 있음 + 다음 실행 예정·trigger·쿼터·엔진 연결 상태 (30분마다, 실행 시작·끝)

# 운영자 (v0 아님, role=admin, 관리 웹이 부름, membership.md 4절 — 자리만, 구현은 배포 때)
GET    /admin/users?email=&tier=&cursor=  사용자 목록·이메일 찾기 (사용량·용량 포함, 내용은 안 줌)
GET    /admin/users/{id}/usage?from=&to=  날짜별 편수·용량·서명 URL 수
PATCH  /admin/users/{id}                  {tier?, status?: active|suspended, note}
GET    /admin/invites | PUT /admin/invites/{email} {tier, note} | DELETE /admin/invites/{email}
GET    /admin/tiers | PUT /admin/tiers    등급 정의 (새 버전)
PUT    /admin/signup                      {open: true|false} 새 가입 막기
GET    /admin/audit                       관리자 감사 로그

# 상태 (v0 아님, 앱 공용)
GET    /status                            일꾼별 마지막 연결, 지금 하는 일, 열린 워치독 알림, 오늘 만든 편수, 엔진 사용률
```

- 클라이언트: 데스크톱 앱(Rust, `reqwest` + `serde`)과 iPhone 앱(Flutter, `http`/`dio`)이 같은 API를 써요. 웹은 나중.
- 장기 초안에서는 데스크톱 앱이 일꾼의 JSON 이벤트로 진행 상태를 보고, 다른 기기는 `/status`·`/queue`를 주기적으로 불러요(실시간 푸시 없음).
