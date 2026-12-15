# NotebookLM 외부 호출 조사 (2026-12-05 기준)

> **참고용 보관.** 2026-12-06 사용자 결정으로 NotebookLM·Gemini는 쓰지 않아요. 제품 기능도 선택지도 아니고, 조사 기록만 남겨 둔 문서예요.

> 참고: 구글이 2026년 7월 NotebookLM 이름을 **Gemini Notebook**으로 바꿨다는 보도가 있어요.
> 이 문서에서는 익숙한 이름 NotebookLM을 같이 씁니다.

## 결론 먼저

| 경로 | 노트북 생성 | PDF·MD 업로드 | **팟캐스트 생성** | MP3 받기 | 개인 계정 | 비용 | 안정성 |
|------|:--:|:--:|:--:|:--:|:--:|------|------|
| ① Gemini Notebook API (공식, 개인용 미리보기) | ✅ | ✅ | ❌ (로드맵) | ❌ | ✅ | 미리보기 동안 무료 | 높음(공식) |
| ② NotebookLM Enterprise API (Google Cloud) | ✅ | ✅ | ✅ `audioOverviews.create` | △ (불확실) | ❌ 엔터프라이즈 라이선스 | 유료 | 높음 |
| ③ Podcast API (Google Cloud, 독립형) | — | 텍스트 입력 | ✅ MP3 출력 | ✅ | ❌ 일부 고객만 허용 | 유료 | 높음 |
| ④ `notebooklm-py` (비공식, 내부 API) | ✅ | ✅ | ✅ | ✅ | ✅ 내 계정 그대로 | 무료(내 쿼터) | **낮음** |
| ⑤ 브라우저 자동화 (Playwright, Claude in Chrome) | ✅ | ✅ | ✅ | ✅ | ✅ | 무료 | 매우 낮음 |

**추천: ④ `notebooklm-py`로 시작하고, ①에 팟캐스트 생성이 열리면 갈아탄다.**
업로드 같은 부분은 지금도 ① 공식 API로 할 수 있지만, 생성은 결국 ④로 해야 해서 처음엔 ④ 하나로 통일하는 게 단순해요.
코드는 `NotebookBackend` 인터페이스로 감싸서 나중에 백엔드만 바꾸면 되게 만들어요([worker-pipeline](../architecture/worker-pipeline.md)).

---

## ① Gemini Notebook API — 공식, 개인 계정용 (Public Preview)

- 문서: https://developers.google.com/notebook/docs
- 상태: **Early Access Public Preview**, 2026년 11월 초 공개. 개인 Google 계정만 지원(Workspace 계정 안 됨).
- 할 수 있는 것
  - 노트북: `CreateNotebook`, `GetNotebook`, `ListNotebooks`, `UpdateNotebook`
  - 소스: `CreateSource`(URL, YouTube, 텍스트, **Markdown**), `GetSource`(상태 PROCESSING/ACTIVE/FAILED 폴링), `ListSources`
  - 파일 업로드: `POST https://notebook.googleapis.com/upload/v1/{parent=notebooks/*}/sources:upload` — **PDF**, DOCX, Markdown 등, 최대 200 MiB
- **못 하는 것**: 노트북에 질문하기, **오디오 오버뷰 등 산출물 생성**, 노트북·소스 삭제
- 로드맵(공식 문서): Workspace 계정 지원 / 노트북·소스 삭제 / Drive URL 소스 / 노트북에서 정보 조회 / **Generating artifacts**
- 인증: **OAuth 2.0만** (API 키 안 됨). 스코프 `https://www.googleapis.com/auth/notebook`. 
  Google Cloud 프로젝트에서 API 켜고 OAuth 클라이언트 만든 뒤 InstalledAppFlow로 로그인. 액세스 토큰 1시간, 리프레시 토큰으로 갱신.
  처음 한 번은 notebook.google.com에 로그인해 둬야 함(안 하면 404).
- 한도(미리보기 동안 무료): 프로젝트당 읽기·쓰기 각 100 RPM, 사용자당 `CreateSource`·업로드 20/분. 
  무료 계정은 노트북 100개, 노트북당 소스 50개.
- 원격 MCP 서버도 있음: `https://notebook.googleapis.com/mcp` (도구 7개, 업로드·생성 없음)

→ **지금 쓸모**: "노트북 만들고 PDF·리뷰 올리기"까지는 공식으로 가능. 팟캐스트는 안 됨. 
"Generating artifacts"가 열리면 가장 먼저 옮길 대상.

## ② NotebookLM Enterprise API

- 문서: https://docs.cloud.google.com/gemini/enterprise/notebooklm-enterprise/docs/api-audio-overview
- `notebooks.audioOverviews.create`로 팟캐스트 생성 가능(노트북당 1개, 생성에 몇 분), `delete`도 있음.
- 하지만 **Gemini Enterprise 라이선스가 필요한 회사용**이고, 결과 파일 다운로드 방법이 문서에 분명하지 않다는 지적도 있음.
- → 개인 용도로는 비용·자격 면에서 맞지 않음. **제외.**

## ③ Podcast API (Google Cloud 독립형)

- 문서: https://docs.cloud.google.com/agentspace/notebooklm-enterprise/docs/podcast-api
- 노트북 없이 텍스트 컨텍스트를 넣으면 **MP3를 돌려주는** 배치용 API. 정확히 우리 용도에 맞음.
- 단, 문서에 **"일부 Google Cloud 고객에게만 제공"** 이라고 되어 있고 과금됨.
- → 접근 신청이 된다면 가장 깔끔한 대안. **열린 질문으로 남김**([roadmap](../product/roadmap.md)).

## ④ notebooklm-py — 비공식 Python 라이브러리 ★ 추천

- 저장소: https://github.com/teng-lin/notebooklm-py (MIT, PyPI `notebooklm-py`)
- NotebookLM 웹앱이 내부적으로 쓰는 API를 그대로 호출. **구글과 무관, 언제든 깨질 수 있음**("Use at Your Own Risk").
- 기능: 노트북 생성, PDF·텍스트·Markdown·URL 소스 추가, **오디오 오버뷰 생성**(형식 4가지: deep-dive / brief / critique / debate, 길이 3단계, 50개 이상 언어), 완료 대기, 오디오 다운로드
- 인증
  - `notebooklm login` → 브라우저로 구글 로그인, 쿠키를 `~/.notebooklm/profiles/default/storage_state.json`에 저장
  - `notebooklm login --browser-cookies chrome` 으로 이미 로그인된 Chrome 쿠키 재사용 가능
  - 세션은 보통 **며칠~몇 주** 유지. 무인 운영은 `notebooklm auth refresh --quiet`를 주기적으로 실행
  - master token 방식도 있으나 **계정 전체 권한 토큰**이라 위험 → 쓰지 않음
- 사용 예 (README 기준)
  ```bash
  notebooklm create "2412.01234 - Paper Title"
  notebooklm use <notebook_id>
  notebooklm source add ./paper.pdf
  notebooklm source add ./review.md
  notebooklm generate audio "한국어로, 리뷰의 비판 포인트를 꼭 다뤄 줘" --language ko --wait
  notebooklm download audio ./episode.m4a
  ```
  Python: `NotebookLMClient.from_storage()` → `notebooks.create` → `artifacts.generate_audio(nb.id, instructions=...)` → `wait_for_completion` → `download_audio`
  (형식·길이 옵션의 정확한 플래그 이름은 설치 후 `notebooklm generate audio --help`로 확인 필요)
- **Claude Code 스킬**(`notebooklm skill install`)과 **MCP 서버**(`notebooklm-mcp`)도 제공 → Claude 예약 작업에서 바로 쓸 수 있음
- 위험
  - 구글이 내부 API를 바꾸면 하루아침에 멈춤 → 알림으로 바로 알 수 있게 하고, 고칠 때까지 큐는 "리뷰까지만" 진행
  - 과도한 호출 시 계정 제한 가능 → 하루 2~4편, 호출 간격 두기
  - 약관 위반 소지 → **메인 계정 대신 팟캐스트 전용 구글 계정** 사용을 권장

## ⑤ 브라우저 자동화

- Playwright 스크립트(예: `israelbls/notebooklm-podcast-automator`) 또는 Claude in Chrome / computer use로 화면을 직접 조작.
- UI가 바뀔 때마다 깨지고, 예약 작업에서 화면을 점유함 → **④가 깨졌을 때의 비상용**으로만.

---

## 쿼터 (무료 계정)

출처마다 말이 다르고 구글 공식 도움말로 확인하지 못했어요.

- **2026-09-02 이후(가장 많이 보고됨)**: 오디오 오버뷰 일일 개수 제한이 없어지고, 채팅과 같은 **사용량 예산을 공유**, 예산은 **5시간마다 회복**, 별도로 **주간 한도**가 있음. 긴/복잡한 오버뷰일수록 더 많이 소모.
- 이전 정보: 무료 하루 3개, AI Pro 20개.
- 사용자 체감: 한 번에 2편 정도 → 위 설명과 맞음.

→ 설계: **6시간마다 1편**(기본) 또는 **12시간마다 2편**. 생성 실패가 쿼터 때문이면(에러 메시지로 판별) 다음 회차로 미룸. 
주간 한도에 걸리면 그 주는 "리뷰만" 만들어 두고 팟캐스트는 다음 주에 몰아서.

## 출처

- [Gemini Notebook API 공식 문서](https://developers.google.com/notebook/docs)
- [Manage audio overview (Enterprise API)](https://docs.cloud.google.com/gemini/enterprise/notebooklm-enterprise/docs/api-audio-overview)
- [Generate podcasts (Podcast API)](https://docs.cloud.google.com/agentspace/notebooklm-enterprise/docs/podcast-api)
- [teng-lin/notebooklm-py](https://github.com/teng-lin/notebooklm-py), [PyPI](https://pypi.org/project/notebooklm-py/)
- [israelbls/notebooklm-podcast-automator](https://github.com/israelbls/notebooklm-podcast-automator)
- [Does Gemini Notebook have an API? (Nov 2026)](https://autocontentapi.com/blog/does-notebooklm-have-an-api)
- [NotebookLM Daily Limits 2026 (Elephas)](https://elephas.app/blog/notebooklm-daily-limit)
- [NotebookLM Audio Overview Limit (fast.io)](https://fast.io/resources/notebooklm-audio-overview-limit/)
