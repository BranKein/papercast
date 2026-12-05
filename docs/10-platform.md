# 10. 플랫폼: 웹·클라우드 백엔드·휴대폰 앱

로컬 CLI만으로 끝내지 않고, **어디서든 큐를 관리하고 들을 수 있는 서비스**로 키우는 안이에요.
가장 중요한 원칙은 그대로예요: **Claude·Codex·NotebookLM·TTS 같은 무거운 일은 내 Mac에서만** 하고, 클라우드는 저장·보여주기만 해요. 클라우드에서는 LLM을 부르지 않아요.

## 1. 전체 구조

```
 ┌──────── 휴대폰 앱 / 웹 (papercast.yeonhyuk.me) ────────┐
 │  Google 로그인 · 추천 보기 · 큐 관리 · PDF 올리기 · 듣기  │
 └───────────────▲───────────────────────────┬────────────┘
                 │ HTTPS (Google ID 토큰)     │ 오디오·대본 (서명 URL)
 ┌───────────────┴───────── AWS (서버리스) ───▼────────────┐
 │ API Gateway + Lambda   DynamoDB(큐·추천·에피소드)        │
 │ S3(PDF·오디오·대본·리뷰) + CloudFront                    │
 └───────────────▲──────────────────────────────────────────┘
                 │ 바깥으로 나가는 요청만 (작업 가져오기·결과 올리기)
 ┌───────────────┴──────── 내 Mac: papercast worker ────────┐
 │ 추천 후보 계산 · PDF 받기 · 리뷰(Claude) · 대본(Codex)     │
 │ 오디오(NotebookLM 또는 TTS) · 결과 업로드                 │
 │ 트리거: Claude Desktop 예약 작업 / launchd                │
 └───────────────────────────────────────────────────────────┘
```

- **Mac은 서버가 아니라 일꾼이에요.** 클라우드에 "다음 일 줘"라고 물어보고 결과를 올리기만 해서 Mac 쪽에 포트를 열 필요가 없어요.
- 큐와 추천 목록의 **원본은 클라우드(DynamoDB)** 에 있어요. 휴대폰에서 바꾼 순서를 Mac 일꾼이 다음 회차에 그대로 따라요.
- 03 문서의 로컬 SQLite는 일꾼의 작업용 캐시(HTTP 캐시, 진행 상태)로만 남겨요.
- 로컬 웹 UI는 따로 안 만들어요. 클라우드 웹 하나로 PC·휴대폰 모두 써요.

## 2. EC2 vs 서버리스

| | EC2 (예: t4g.small) | 서버리스 (Lambda + API Gateway + DynamoDB) |
|---|---|---|
| 월 비용 | 약 $12~ + 디스크·IP | 사용량이 적어서 **거의 0~수 달러** |
| 운영 | OS 업데이트, 프로세스 관리, 보안 패치 | 없음 |
| 기존 인프라 | vibe-infra에 모듈 없음 | **vibe-infra에 이미 있음** (`sites/vibe-museum-ideas`: API Gateway + Lambda + DynamoDB + SES) |
| 맞는 경우 | 오래 도는 작업, 웹소켓 | 요청이 띄엄띄엄 오는 지금 경우 |

**추천: 서버리스.** 클라우드 쪽 일은 "목록 저장·조회, 파일 주소 발급" 정도라 가벼워요. vibe-infra의 원칙("백엔드는 가급적 서버리스")과도 맞아요. 나중에 오래 도는 일이 생기면 그때 EC2나 컨테이너를 붙여요.

## 3. 로그인 (Google)

- 웹·앱: Google 로그인으로 **ID 토큰**을 받아요.
- API: Lambda authorizer가 Google 공개키로 토큰을 검증하고, **허용 이메일 목록**(처음엔 나 한 명)에 있는지 확인해요.
  - Cognito까지 쓸 필요는 없어요. 사용자가 늘면 그때 붙여요.
- warehouse-tycoon에서 이미 Google OAuth 클라이언트를 만들고 동의 화면을 게시한 경험이 있어서, 같은 Google Cloud 프로젝트에 **웹 클라이언트 ID와 iOS·Android 클라이언트 ID**를 추가하면 돼요.
- Mac 일꾼은 사람 로그인 대신 **일꾼 전용 토큰**(SSM에 저장, Mac에서는 키체인)으로 인증해요.

## 4. 데이터 모델 (DynamoDB 테이블 하나)

| 항목 | 키 | 주요 필드 |
|------|----|-----------|
| Paper | `PAPER#<key>` | 제목, 저자, 연도, 학회, arXiv/DOI/S2 ID, 초록 |
| QueueItem | `USER#<id>` / `QUEUE#<position>` | paper, tier, 상태, 추가한 곳(manual/추천), 메모 |
| Recommendation | `USER#<id>` / `REC#<score>#<paper>` | 전략(S1~S5), 점수, 추천 이유, 숨김 여부 |
| Episode | `USER#<id>` / `EP#<done_at>` | paper, 오디오 방식(NotebookLM/TTS 엔진), 길이, S3 키(오디오·대본·리뷰), 재생 위치, 평점 |
| Job | `JOB#<id>` | 단계, 시도 횟수, 오류, 일꾼 하트비트 |
| Settings | `USER#<id>` / `SETTINGS` | 키워드, arXiv 카테고리, 주기, 하루 편수, 기본 오디오 방식 |

연구 노트(`research/`)는 개인 연구 내용이라 **클라우드에 올리지 않고** Mac에만 둬요. 클라우드에는 거기서 나온 검색 키워드만 올라가요.

## 5. API (초안)

```
GET    /recommendations?strategy=&q=      추천 목록
POST   /recommendations/{id}/hide         관심 없음(👎 학습)
GET    /queue                             큐
POST   /queue                             추가 {arxiv|doi|url|recId}
PATCH  /queue/{id}                        순서·tier 변경, 지금 바로
DELETE /queue/{id}
POST   /uploads/pdf                       S3 업로드용 서명 URL 발급 → 업로드 후 큐에 추가
GET    /episodes, /episodes/{id}          에피소드, 오디오·대본 서명 URL
POST   /episodes/{id}/rating | /progress  평점, 재생 위치
GET    /feed/{secret}.xml                 개인 팟캐스트 RSS (비밀 토큰 주소)

# 일꾼 전용
POST   /worker/claim                      다음 작업 가져오기
POST   /worker/jobs/{id}/status           단계 보고
POST   /worker/jobs/{id}/artifacts        업로드용 서명 URL 받기 → 오디오·대본·리뷰 올리기
PUT    /worker/recommendations            추천 후보 일괄 갱신
```

## 6. 웹 화면

```
┌─────────────────────────────────────────────────────────┬────────────────────┐
│ Papercast   [추천] [에피소드] [설정]        ▶ 지금 생성 중: … 3/5 │  내 큐  (12)      │
├─────────────────────────────────────────────────────────┤ ┌────────────────┐ │
│ 필터: [전체] [내 연구] [인용 따라가기] [비슷한 논문] [새 논문] [탐험] │ │ PDF를 여기 끌어 놓기│ │
│                                                         │ └────────────────┘ │
│ ┌──────────────┐ ┌──────────────┐ ┌──────────────┐     │ 📌 지금 바로       │
│ │ 제목          │ │ 제목          │ │ 제목          │     │  1. 논문 A  ≡      │
│ │ 저자·학회·연도 │ │ …            │ │ …            │     │ 내가 넣은 것       │
│ │ 🔬 내 연구 관련 │ │ 🔗 X가 인용   │ │ 🆕 오늘 arXiv │     │  2. 논문 B  ≡      │
│ │ "추천 이유 한 줄"│ │              │ │              │     │  3. 논문 C  ≡      │
│ │ [초록] [+큐] [✕]│ │              │ │              │     │ 추천에서 온 것     │
│ └──────────────┘ └──────────────┘ └──────────────┘     │  4. …             │
│        ⇢ 카드를 오른쪽 큐로 끌어다 놓으면 추가               │ 예상: 오늘 19:00   │
└─────────────────────────────────────────────────────────┴────────────────────┘
```

- **메인(추천)**: 카드 그리드. 전략별 필터, 검색, 초록 펼치기, ✕(관심 없음)
- **오른쪽 사이드바(큐)**: 항상 보임
  - 추천 카드를 끌어다 놓으면 원하는 위치에 추가
  - 큐 안에서 끌어서 순서 바꾸기, 구역(지금 바로 / 내가 넣은 것 / 추천)을 넘나들며 이동
  - 맨 위 영역에 **PDF 파일을 끌어다 놓으면** 업로드 후 큐에 추가(제목은 일꾼이 PDF에서 읽어 채움)
  - 항목마다 예상 생성 시각 표시
- **에피소드**: 목록 + 플레이어(배속, 이어듣기), 대본(지금 말하는 대사 강조), 리뷰 탭, 👍/👎
- **설정**: 키워드, arXiv 카테고리, 팔로우 저자, 주기·하루 편수, 기본 오디오 방식(NotebookLM / TTS 엔진), 일꾼 상태(마지막 연결 시각)
- 휴대폰 폭에서는 사이드바가 아래 탭(추천 / 큐 / 듣기)으로 바뀌어요.

기술: React + Vite + TypeScript, 끌어 놓기는 `dnd-kit`, 서버 상태는 TanStack Query. 정적 빌드를 S3 + CloudFront로(vibe-infra `modules/static-site`).

## 7. 휴대폰 앱

| 안 | 장점 | 단점 |
|----|------|------|
| A. 반응형 웹 + 개인 RSS를 팟캐스트 앱에 구독 | 추가 개발 거의 없음, 팟캐스트 앱의 백그라운드 재생·배속·다운로드 그대로 | 대본 보며 듣기·평점은 웹으로 |
| B. PWA (홈 화면에 추가) | 웹 코드 그대로, 웹 푸시 | iOS에서 백그라운드 오디오·잠금화면 제어가 불안정 |
| C. **Expo(React Native) 앱** | 백그라운드 재생·잠금화면 제어(`react-native-track-player`), 오프라인 다운로드, 푸시, 웹과 TS 코드 공유 | 앱 빌드·설치 관리(개인용은 TestFlight/개발 빌드로 충분) |

**추천: A로 먼저 쓰고, 대본 보며 듣기가 아쉬우면 C.** 알림은 처음엔 ntfy, 앱을 만들면 Expo 푸시로 바꿔요.

## 8. 어디서 만들까: vibe-coding-playground

`~/vibe-coding-playground`에 이미 이런 게 있어요.
- **vibe-infra** (비공개, Terraform): S3 + CloudFront 정적 사이트 모듈, 서버리스 스택 예시(`sites/vibe-museum-ideas`), Cloudflare DNS(`*.yeonhyuk.me`), GitHub Actions(PR에서 plan, main에서 apply), OIDC
- **배포 방식**: 프로젝트 저장소에 `v*` 태그를 push하면 배포(`docs/deploy.md`)
- **Google OAuth 경험**: warehouse-tycoon 클라우드 저장
- **작업 규칙**: 아이디어는 `ideas/`에 먼저 쓰고, 저장소는 사용자가 만든 뒤 서브모듈로 연결

그래서 이렇게 옮기는 걸 제안해요.

| 무엇 | 어디 |
|------|------|
| 아이디어 문서 | `vibe-coding-playground/ideas/papercast.md` (이 기획 문서 요약 + 링크) |
| 코드 저장소 | `BranKein/vibe-papercast` (사용자가 생성) → `projects/papercast` 서브모듈 |
| 저장소 안 구성 | `web/`(React), `api/`(Lambda), `worker/`(Mac 일꾼, Python), `app/`(Expo, 나중), `docs/`(이 문서들) |
| 인프라 | vibe-infra `sites/vibe-papercast`(웹, 정적) + `sites/vibe-papercast-api`(API Gateway + Lambda + DynamoDB + S3) |
| 주소 | `papercast.yeonhyuk.me`, API는 `api.papercast.yeonhyuk.me` 또는 `/api` 경로 |

**공개 여부**: 이 서비스는 내 개인 큐와 오디오를 담아서, SEO·애드센스 규칙(공개 웹 프로젝트용)은 적용하지 않고 로그인 뒤에만 보이게 하는 걸 기본으로 해요. 박물관에 전시할지는 따로 정해요.

## 9. 비용 감 (월, 하루 4편 기준)

- S3: 오디오 편당 20~30MB × 120편 ≈ 3GB → 1달러 미만
- CloudFront 전송: 혼자 듣는 양이면 무료 구간 안
- Lambda·API Gateway·DynamoDB: 무료 구간 수준
- 클라우드 TTS를 쓰면 한 편 수백 원~천 원 추가 (09 문서)
