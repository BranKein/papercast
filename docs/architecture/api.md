# API (초안)

모든 사용자 API는 Google ID 토큰(Bearer), 일꾼 API는 일꾼 전용 토큰으로 인증해요([backend](backend.md)). 저장 구조는 [data-model](data-model.md).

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
POST   /worker/heartbeat                  살아 있음 + 다음 tick 예정 시각·쿼터 상태 (tick마다, 그리고 30분마다)

# 상태 (앱·데스크톱 공용)
GET    /status                            일꾼 마지막 연결 시각, 열린 워치독 알림, 오늘 만든 편수
```

- 클라이언트: 데스크톱 앱(Rust, `reqwest` + `serde`)과 iPhone 앱(Flutter, `http`/`dio`)이 같은 API를 써요. 웹은 나중.
- 스키마는 구현 때 OpenAPI 파일 하나(`backend/openapi.yaml`)로 고정하고, 양쪽 클라이언트 타입은 거기서 맞춰요. (제안)
