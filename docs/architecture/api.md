# API (초안)

인증은 백엔드가 발급한 자체 토큰이에요. Google ID 토큰은 `/auth/google`에서 한 번만 써요([security](security.md) 4.1). 사용자 API는 **사용자 access**(`scope=user`), 일꾼 API는 **기기 access**(`scope=worker`)로만 불러요. 모든 데이터는 토큰의 사용자 것만 보이고, 남의 ID는 404예요. 저장 구조는 [data-model](data-model.md).

```
# 인증·기기 (security.md 4)
POST   /auth/google                       {id_token} → {access(15분), refresh(30일)}. 초대 목록 확인
POST   /auth/refresh                      {refresh} → 새 쌍 (회전, 재사용 감지 시 그 계열 전부 끊기)
POST   /auth/logout                       지금 세션 끊기
POST   /auth/sessions/revoke-all          모든 세션 끊기
POST   /auth/device                       {device_id, device_secret} → 기기 access(15분, /worker/* 만)
GET    /me                                프로필, 등급과 한도, 오늘 편수, 저장 용량
GET    /devices                           기기 목록 (이름, 종류, 마지막 연결, 상태)
POST   /devices                           {name, kind: worker|iphone} → worker면 {device_id, device_secret(한 번만)}, iphone이면 지금 세션을 기기에 묶음
DELETE /devices/{id}                      폐기 (잡고 있던 작업 풀어 줌)
GET    /audit?before=                     보안 기록

# 추천
GET    /recommendations?strategy=&q=      추천 목록
POST   /recommendations/{id}/hide         관심 없음(👎 학습)

# 큐 (항목 = 논문 하나 + 목표 단계)
GET    /queue                             항목 목록 (단계별 상태 포함)
POST   /queue                             추가 {arxiv|doi|url|recId|uploadId, target?, tier?, note?}  target 없으면 설정 default_target
PATCH  /queue/{id}                        {position, tier, now, target}  target을 올리면 남은 단계만 다시 대기
POST   /queue/{id}/retry                  실패 단계 다시 {stage, engine?}  engine을 주면 그 엔진으로 한 번
DELETE /queue/{id}
POST   /uploads/pdf                       {size, sha256} → 서명 URL (50MB, application/pdf) → 업로드 후 POST /queue {uploadId}

# 결과
GET    /items/{id}/review                 리뷰 마크다운 서명 URL (리뷰만 목표인 항목도)
GET    /items/{id}/script                 대본 서명 URL
GET    /episodes, /episodes/{id}          에피소드, 대본 서명 URL
GET    /episodes/{id}/audio?mode=stream|download   오디오 서명 GET URL(15분) + sha256·크기 (security.md 4.6a)
POST   /episodes/{id}/rating | /progress  평점, 재생 위치
POST   /episodes/{id}/regenerate          다른 프롬프트 버전·엔진으로 다시 만들기 {prompt_overrides, engine_overrides} → 큐에 추가

# RSS
GET    /feed/{token}.xml                  개인 팟캐스트 RSS
GET    /feed/{token}/audio/{episode_id}   → 짧은 서명 URL로 넘겨 줌
POST   /feed/rotate                       새 RSS 주소 (옛 것 무효)

# 설정
GET    /settings | PUT /settings          키워드·주기·오디오·워치독·engines·engine_limits·default_target·items_per_tick

# 프롬프트 (prompts.md)
GET    /prompts                           종류별 현재 버전·지정 버전 요약
GET    /prompts/{kind}/versions           버전 기록 (메모, 시각, 에피소드 수, 👍 비율)
GET    /prompts/{kind}/versions/{v}       본문
POST   /prompts/{kind}/versions           새 버전 {body, note, base_version, activate} — 자리·크기 검사, base_version 다르면 409
PUT    /prompts/{kind}/active             현재 버전 바꾸기(되돌리기) {version}

# 일꾼 전용 (기기 access)
POST   /worker/claim                      {item_id?, until?, engines: {claude: {state, remaining_pct}, codex: …}} → 다음 Job (이미 된 단계는 건너뜀, 조건부 쓰기로 한 기기만). item_id는 수동 실행. **오디오 단계**를 줄 때만 등급의 하루 오디오 편수를 검사: 그날 올라간 오디오 + 지금 생성 중인 오디오 작업 ≥ 한도면 오디오 Job 없이 {stop_reason: daily_limit, resets_at}. 리뷰·대본 Job은 한도와 상관없이 줌
POST   /worker/jobs/{id}/status           단계 보고 {state, pct, error?, engine_used?, stop_reason?(user|usage_low)}
POST   /worker/jobs/{id}/artifacts        {kind, sha256, size, content_type} → 서명 URL (키는 서버가 정함)
POST   /worker/jobs/{id}/artifacts/{kind}/complete   업로드 확인 → 해시·크기 맞으면 반영. kind=audio면 그날 episodes_uploaded +1
PUT    /worker/recommendations            추천 후보 일괄 갱신
GET    /worker/prompts                    이번 실행에 쓸 종류별 버전·본문·sha256
GET    /worker/settings                   engines·남은 사용량 기준·items_per_tick 등 일꾼에 필요한 설정
POST   /worker/heartbeat                  살아 있음 + 다음 실행 예정·trigger·쿼터·엔진 연결 상태 (30분마다, 실행 시작·끝)

# 운영자 (role=admin, 관리 웹이 부름, membership.md 4절 — 자리만, 구현은 배포 때)
GET    /admin/users?email=&tier=&cursor=  사용자 목록·이메일 찾기 (사용량·용량 포함, 내용은 안 줌)
GET    /admin/users/{id}/usage?from=&to=  날짜별 편수·용량·서명 URL 수
PATCH  /admin/users/{id}                  {tier?, status?: active|suspended, note}
GET    /admin/invites | PUT /admin/invites/{email} {tier, note} | DELETE /admin/invites/{email}
GET    /admin/tiers | PUT /admin/tiers    등급 정의 (새 버전)
PUT    /admin/signup                      {open: true|false} 새 가입 막기
GET    /admin/audit                       관리자 감사 로그

# 상태 (앱 공용)
GET    /status                            일꾼별 마지막 연결, 지금 하는 일, 열린 워치독 알림, 오늘 만든 편수, 엔진 사용률
```

- 향후 `POST /episodes/{id}/progress`는 [재생 진행 상태 동기화 필드와 충돌 규칙](data-model.md#14-재생-진행-상태-동기화)을 따라요.
- 클라이언트: 데스크톱 앱(Rust, `reqwest` + `serde`)과 iPhone 앱(Flutter, `http`/`dio`)이 같은 API를 써요. 웹은 나중.
- 데스크톱 앱은 진행 상태를 일꾼의 JSON 이벤트로 바로 보고, 다른 기기는 `/status`·`/queue`를 주기적으로 불러요(실시간 푸시 없음).
- 스키마는 구현 때 OpenAPI 파일 하나(`backend/openapi.yaml`)로 고정하고, 양쪽 클라이언트 타입은 거기서 맞춰요. (제안)
