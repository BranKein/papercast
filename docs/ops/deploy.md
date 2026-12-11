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

### 백엔드 v0 배포 순서 (사용자가 할 일)

코드와 Terraform 초안은 저장소에 있고, 실제 AWS 변경·비밀 값은 사용자가 vibe-infra로 해요. 명령어는 [backend/README.md](../../backend/README.md) "배포 순서"에 모두 있어요.

1. `bash backend/scripts/package.sh` → arm64 ZIP(`backend/dist/`, git 제외).
2. `aws ssm put-parameter --type SecureString`으로 기기 pepper 저장. Terraform은 파라미터 이름만 Lambda에 넘기고, Lambda가 시작할 때 SSM에서 직접 읽어서 상태 파일에 값이 남지 않아요(2026-12-11 결정).
3. `backend/deploy/terraform/`을 vibe-infra `sites/vibe-papercast-api/`로 복사 → PR plan 검토 → 병합 시 apply. 필요한 변수·권한은 [Terraform README](../../backend/deploy/terraform/README.md).
4. `aws dynamodb put-item`으로 초대 이메일 항목(`PK=INVITE#<소문자 이메일>`, `SK=INVITE`) 등록.
5. `curl`로 스모크 테스트(토큰 없는 `/me` → 401), 앱으로 첫 로그인 → 사용자 ID를 찾아 `pending_upload_user_ids`에 추가하고 다시 apply(명령은 backend/README.md 6번).
6. 도메인(`api.papercast.yeonhyuk.me`)은 ACM 인증서·DNS 연결 후 `domain_name`·`certificate_arn` 변수로 켜요.

### 폰 연결 순서 (이 Mac → 계정 → 폰 앱, 사용자가 할 일)

백엔드가 배포된 뒤(위 순서 1~5), 이 Mac에서 만든 에피소드가 폰에 보이게 하려면 한 번만 해요. 전제: Google Cloud에서 **데스크톱 앱** OAuth 클라이언트를 만들어 두었고, 그 클라이언트 ID가 백엔드 `GOOGLE_CLIENT_IDS`에 들어 있어야 해요.

1. **설정 3개 넣기.** 터미널에서 실행해요. 데이터 폴더가 기본값(설치한 앱)이면 `--home`은 필요 없고, `cargo run`(개발용 앱)이면 `--home ~/Library/Application\ Support/Papercast-dev`를 붙여요. 시크릿은 저장소에 올리지 않는 사용자 파일(`<데이터 폴더>/config.toml`)에만 저장돼요. Google은 데스크톱 앱의 시크릿을 기밀로 보지 않지만 공개하지는 않아요.
   ```sh
   papercast-cli config set sync.api_base_url https://<api_base_url 출력값>
   papercast-cli config set sync.google_desktop_client_id <클라이언트 ID>.apps.googleusercontent.com
   papercast-cli config set sync.google_desktop_client_secret <클라이언트 시크릿>
   ```
2. **연결.** 데스크톱 앱 설정 탭의 "폰과 연결" 카드에서 "폰과 연결하기"를 눌러요(터미널이면 `papercast-cli phone connect`). 브라우저에서 Google 로그인을 5분 안에 마쳐요. 초대 목록(DynamoDB `INVITE#<이메일>`)에 있는 계정이어야 해요. 성공하면 기기 비밀이 macOS 키체인(`papercast.device`)에 저장되고, 로그인 토큰은 저장하지 않아요. `papercast-cli phone status`로 `connected: true`를 확인해요.
   연결 중에는 같은 데이터 폴더를 지정해 `papercast-cli phone cancel`로 취소할 수 있어요. 브라우저 탭을 닫았다면 바로 연결을 다시 시도할 수 있어요.
3. **업로드 확인.** 이미 만든 에피소드를 바로 올리려면 `papercast-cli sync`를 실행해요(이후에는 `tick`·`run`이 끝날 때 자동으로 올려요). 데스크톱 라이브러리 에피소드 탭에 "폰에 올림"이 보이면 성공이에요. 오프라인이면 조용히 "폰에 올리기 대기"로 남고 다음 실행에서 다시 시도해요.
4. **폰에서 확인.** 모바일 앱을 같은 Google 계정으로 로그인하면 목록에 에피소드가 나타나요. 오디오는 올라간 뒤(오디오가 검증돼야) 목록에 보여요.
5. **연결 해제.** 설정 탭에서 "연결 해제"(또는 `papercast-cli phone disconnect`)는 이 Mac의 키체인 자격만 지워요. 서버의 기기 등록은 그대로 남아요. 서버 쪽 폐기는 `DELETE /devices/{id}`(사용자 로그인 필요)인데 앱 화면은 아직 없어요.

문제가 생기면: `phone connect`의 오류 코드는 [cli.md 4.15](../architecture/cli.md)에 있어요. 실행 로그는 `<데이터 폴더>/logs/papercast.jsonl`이고 토큰·비밀은 남기지 않아요.

### TTS 설치

기본 백엔드인 Qwen3로 로컬에서 음성을 만들려면 저장소 루트에서 일꾼을 설치해 주세요.

```sh
uv tool install --reinstall --editable "./worker[tts,supertonic]" --python 3.12
```

두 백엔드(Qwen3, Supertonic)를 모두 쓸 수 있게 extra 두 개를 같이 설치해요.

Qwen3는 첫 오디오 실행 때 저장소에 포함된 확정 목소리(A=지윤, B=도현)를 데이터 폴더의 `voices/A.wav`와 `voices/B.wav`에 자동으로 복사해요. 새 데이터 폴더에서도 같은 목소리를 사용해요. 목소리를 바꾸려면 데이터 폴더의 해당 파일을 교체해 주세요.

번들 참조 파일이 없는 화자만 VoiceDesign으로 생성해요. 모델은 처음 사용할 때 내려받으며, 음성 생성에는 몇 분 걸릴 수 있어요.

Supertonic 3를 쓰려면 저장소 루트에서 다음 명령을 실행해 주세요.

```sh
uv tool install --reinstall --editable "./worker[supertonic]" --python 3.12
papercast-cli config set audio.backend supertonic
```

설치한 CLI에서 두 백엔드를 번갈아 쓰려면 `"./worker[tts,supertonic]"`으로 설치해 주세요. `uv tool list`에서 `papercast`와 `papercast-cli`를 확인할 수 있어요. 선택한 백엔드에 필요한 extra가 빠져 있으면 오디오 단계에서 `tts_not_installed` 오류가 나요.

개발 환경에서는 `worker/`에서 `uv sync --extra supertonic`을 실행해 주세요. 실제 합성 테스트는 `PAPERCAST_TTS_SMOKE=1 uv run --extra supertonic pytest -q -s tests/test_stages_audio.py -k supertonic_smoke`로 실행해요.

Supertonic은 A에 릴리, B에 제임스 고정 음성을 써요. 처음 합성할 때 공식 아카이브에서 약 400 MB를 내려받아 Hugging Face 로컬 캐시에 저장해요. Supertonic으로 만든 에피소드를 사용할 때는 OpenRAIL-M 조건에 따라 음성이 기계로 생성됐음을 표시해 주세요. [모델 라이선스](https://huggingface.co/supertone-oss-archive/supertonic-3/resolve/aafc6e32416a594460b32413efc49d7fe4ce6d46/LICENSE)

### 데스크톱 앱 설치 (내 Mac, 서명 없이)

```sh
cd desktop
./scripts/bundle-app.sh            # 릴리스 빌드 → target/bundle/Papercast.app (ad-hoc 서명)
./scripts/bundle-app.sh --install  # 위에 더해 /Applications(쓸 수 없으면 ~/Applications)로 복사, 실행은 안 함
```
- 앱이 떠 있으면 설치를 거절해요(메뉴 막대의 "종료" 후 다시). 앱 번들만 지우고 다시 복사하며 **데이터 폴더는 건드리지 않아요.**
- 아이콘은 `desktop/app/assets/AppIcon.icns`가 있으면 쓰고 없으면 기본 아이콘이에요. Dock 아이콘 + 메뉴 막대 상주는 `cargo run`과 같아요.
- 이 Mac에서 직접 만든 앱이라 격리(quarantine)·공증 문제는 없지만, ad-hoc 서명은 빌드마다 바뀌어 알림 같은 권한을 다시 물을 수 있어요. 남에게 줄 때는 Developer ID 서명·공증이 필요해요.

#### 개발용과 설치한 앱의 데이터 분리 (2026-12-10)

| | 설치한 앱(릴리스 빌드) | `cargo run`(디버그 빌드) |
|---|---|---|
| 데이터 폴더 | `~/Library/Application Support/Papercast` (워커 기본값, 지금 쓰는 실제 데이터) | `~/Library/Application Support/Papercast-dev` |
| 앱 설정(`app.json`, `playback.json`) | `~/Library/Application Support/PapercastApp` | `~/Library/Application Support/PapercastApp-dev` |

- 데이터 폴더 우선순위: 앱 설정의 `data_home`(설정 화면 "위치 바꾸기") > 환경 변수 `PAPERCAST_HOME` > 위 기본값. 폴더가 다르면 DB·`papercast.lock`도 따로라서 두 앱이 동시에 떠도 서로 막지 않아요.
- 개발 빌드는 메뉴 막대 제목 끝에 `dev`가 붙고, 설정 > 저장 폴더에 "개발용 빌드" 안내가 나와요.
- **주의: 개발 빌드는 처음에 비어 있어요**(예전에 `cargo run`이 쓰던 실제 데이터와 설정은 설치한 앱 쪽에 그대로 있어요). 개발 중 실제 데이터를 보려면 `PAPERCAST_HOME`을 지정해요.
- 둘이 동시에 돌면 Claude·Codex 사용량도 두 배로 나가요.
- Finder에서 켠 앱은 셸 PATH가 없어서, 앱이 시작할 때 PATH를 `기존 PATH + ~/.local/bin + /opt/homebrew/bin + /usr/local/bin + 로그인 셸의 PATH`로 넓혀요(`claude`·`codex`를 일꾼이 찾는 데 필요). `papercast-cli`는 `~/.local/bin`(uv tool)과 로그인 셸에서 찾아요. nvm처럼 `.zshrc`에서만 잡히는 경로는 못 찾으니, 그 경우 `claude`/`codex`를 `~/.local/bin`에 링크해요.
- **`papercast-cli`는 editable 설치라, 저장소 `main`에 병합하면(`git pull`/병합 즉시) 설치한 앱의 일꾼 코드도 바로 바뀌어요.** 일꾼을 건드리는 병합은 앱을 쓰지 않을 때 하고, 병합 뒤에는 앱을 다시 켜요. 앱 코드(Rust)는 `bundle-app.sh --install`을 다시 해야 바뀌어요.

