# 배포와 저장소 위치

## 1. vibe-coding-playground로 옮기기

`~/vibe-coding-playground`에 이미 이런 게 있어요.
- **vibe-infra** (비공개, Terraform): S3 + CloudFront 정적 사이트 모듈, 서버리스 스택 예시(`sites/vibe-museum-ideas`), Cloudflare DNS(`*.yeonhyuk.me`), GitHub Actions(PR에서 plan, main에서 apply), OIDC
- **배포 방식**: 프로젝트 저장소에 `v*` 태그를 push하면 배포(`docs/deploy.md`)
- **Google OAuth 경험**: warehouse-tycoon 클라우드 저장
- **작업 규칙**: 아이디어는 `ideas/`에 먼저 쓰고, 저장소는 사용자가 만든 뒤 서브모듈로 연결

그래서 이렇게 옮기는 걸 제안해요.

| 무엇 | 어디 |
|------|------|
| 아이디어 문서 | `vibe-coding-playground/ideas/papercast.md` (이 기획 문서 요약 + 링크, 2026-12-05 작성, 그 저장소 커밋 318c3fb, **push 안 함**. 그 저장소의 추적 안 되는 `AGENTS.md`는 우리 것이 아니니 건드리지 않음) |
| 코드 저장소 | `BranKein/vibe-papercast` (사용자가 생성) → `projects/papercast` 서브모듈 |
| 저장소 안 구성 | `worker/`(Mac 일꾼, Python), `backend/`(Lambda, Python), `desktop/`(Rust + GPUI), `mobile/`(Flutter, iOS), `docs/`(이 문서들), 웹은 나중 |
| 인프라 | vibe-infra `sites/vibe-papercast-api`(API Gateway + Lambda + DynamoDB + S3 + EventBridge Scheduler). 웹을 만들면 `sites/vibe-papercast`(정적) 추가 |
| 주소 | API `api.papercast.yeonhyuk.me`. 웹을 만들면 `papercast.yeonhyuk.me` |

**공개 여부**: 이 서비스는 내 개인 큐와 오디오를 담아서, SEO·애드센스 규칙(공개 웹 프로젝트용)은 적용하지 않고 로그인 뒤에만 보이게 하는 걸 기본으로 해요. 박물관에 전시할지는 따로 정해요.

## 2. 지금 저장소 구조 (`~/papercast`, 원격 없음)

```
papercast/
├── AGENTS.md, CLAUDE.md   # 에이전트 지침 (CLAUDE.md는 AGENTS.md를 불러옴)
├── README.md              # 문서 색인
├── docs/                  # 기획·설계 문서
├── poc/                   # 오디오 POC (POC팀)
├── worker/                # (예정) Mac 일꾼, Python + uv
├── backend/               # (예정) Lambda, Python
├── desktop/               # (예정) Rust + GPUI
└── mobile/                # (예정) Flutter, iOS
```

## 3. 각 구성요소 배포

| 구성요소 | 배포 방법 |
|---|---|
| backend | vibe-infra Terraform 스택 + `v*` 태그 push 시 GitHub Actions가 Lambda 코드 배포 (vibe-coding-playground `docs/deploy.md` 방식) |
| worker | 4단계부터 데스크톱 앱에 들어가 앱이 실행. 그 전엔 Mac에서 `uv sync` 후 launchd 등록(또는 Claude Desktop 예약 작업). 버전은 하트비트로 보고 |
| desktop | `cargo bundle` 등으로 `.app` 빌드, 안에 `uv`·일꾼 wheel을 같이 넣음([runner](../architecture/runner.md) 5절). 혼자 쓸 때는 서명 없이 로컬 설치, 남에게 줄 때는 Developer ID 서명·공증 |
| mobile | Xcode로 내 iPhone에 직접 설치(무료 계정은 7일마다 다시 설치) → 유료 개발자 계정이 생기면 TestFlight |

### TTS 설치

로컬에서 음성을 만들려면 저장소 루트에서 TTS 의존성을 포함해 일꾼을 설치해 주세요.

```sh
uv tool install --reinstall --editable "./worker[tts]" --python 3.12
```

`uv tool list`에서 `papercast`와 `papercast-cli`가 보이는지 확인해 주세요. `[tts]`를 빼고 설치하면 오디오 단계가 `tts_not_installed` 오류로 실패해요.

첫 오디오 실행 때 VoiceDesign이 데이터 폴더에 `voices/A.wav`와 `voices/B.wav`를 자동으로 만들어요. 모델을 처음 한 번 내려받아야 하고, 목소리를 만드는 데 몇 분 걸릴 수 있어요. 새 데이터 폴더를 쓰면 새 목소리가 만들어져요. 지금 목소리를 유지하려면 기존 데이터 폴더의 `voices/` 폴더를 새 데이터 폴더에 복사해 주세요.

미정: 확정한 목소리를 새 데이터 폴더에 자동으로 넣어 줄지(저장소에 음성 파일을 둘지)는 사용자 결정 필요
