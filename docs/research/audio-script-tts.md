# NotebookLM 없이 팟캐스트 만들기 (대본 + TTS)

NotebookLM은 비공식 라이브러리에 기대야 하고 언제 막힐지 몰라요. 그래서 **대본 쓰기와 음성 합성을 따로 하는 경로**를 두 번째 오디오 방식으로 둡니다.

```
paper.pdf + review.md
   │
   ▼  ① 대본 작가 (Codex 또는 Claude, 로컬 CLI)
script.json  ── 두 진행자의 대사 목록 (화자, 대사, 말투 힌트)
   │
   ▼  ② 대본 편집 (같은 모델로 한 번 더: "귀로 듣기 좋게" 다듬기)
script.final.json
   │
   ▼  ③ TTS (로컬 Qwen3-TTS / VoiceStudio … 또는 클라우드 Gemini·ElevenLabs)
대사별 wav
   │
   ▼  ④ 후처리 (ffmpeg: 이어 붙이기, 사이 쉼, 음량 맞추기, 챕터)
episode.m4a + script.md (자막·대본)
```

코드에서는 `AudioBackend` 인터페이스 하나로 감싸요.
- `NotebookLMBackend`: [notebooklm](notebooklm.md)의 방식
- `ScriptTTSBackend(script_writer, tts_engine)`: 이 문서의 방식

논문마다 어느 쪽을 쓸지 설정에서 고르고, NotebookLM이 실패하거나 쿼터가 막히면 자동으로 이 경로로 넘어가게 할 수 있어요.

---

## 1. 대본 작가: Codex vs Claude

| | Codex (`codex exec`) | Claude (`claude -p`) |
|---|---|---|
| 사용량 | ChatGPT Plus 쪽 → **Claude 사용량을 안 씀** | Claude 구독 |
| 실행 | 로컬 CLI, 무인 실행 가능 | 로컬 CLI, 무인 실행 가능 |
| 사용량 확인 | `node ~/.claude/scripts/codex-usage.mjs --json` | `node ~/.claude/scripts/claude-usage.mjs --json` |
| 역할 분담 (제안) | **대본 쓰기·편집** | **리뷰 쓰기**(지금 품질 유지), 추천 랭킹 |

→ 리뷰는 Claude, 대본은 Codex로 나눠서 두 구독을 고르게 써요. Codex가 막히면 Claude로 넘어가요(Team Harness의 A안 규칙과 같은 방식).

실행 예:
```bash
codex exec --skip-git-repo-check \
  "$(cat prompts/script-writer.md)
   논문: library/<key>/paper.pdf
   리뷰: library/<key>/review.md
   결과를 library/<key>/script.json 에 JSON으로 저장" 
```
(PDF를 Codex가 직접 못 읽으면 `pdftotext`로 뽑은 텍스트를 같이 넘겨요. 0단계에서 확인할 것)

## 2. NotebookLM 같은 대본을 쓰게 하는 프롬프트 설계

NotebookLM이 듣기 좋은 이유를 프롬프트 규칙으로 옮겨요. 기본 형식은 **NotebookLM 심층분석(Deep Dive) 방식**이에요(2026-12-06, POC에서 바꾸는 중).
실제 프롬프트 파일은 POC팀이 `poc/prompts/`에서 만들고 있고, 플랫폼 단계에서는 그 내용이 백엔드의 첫 버전이 돼서 앱에서 고쳐요([prompts](../architecture/prompts.md)). 아래는 뼈대 요약이에요.

**등장인물**
- **진행자 A (지윤)** 와 **진행자 B (도현)**: 둘 다 논문을 읽고 **같이 파고드는 동료**예요. 한 사람이 묻고 한 사람이 가르치는 선생·학생 구도가 아니에요.
- 서로 이어 말하고, 상대 설명에 덧붙이거나 "근데 그게 정말 그럴까요?" 하고 의문을 던져요. 말 분량은 비슷하게(어느 쪽도 60%를 넘지 않게).
- 둘 다 해요체 구어. 청취자를 가끔 직접 불러요("여러분도 이런 경험 있으시죠?").

**구성 (오디오 25분 안팎, 30분을 넘기지 않도록 한국어 최소 10,200자·목표 11,000~12,000자 — 2026-12-11 결정)**
1. **목표 선언 오프닝** (30초~1분): "오늘은 ~을 파헤쳐 보려고 해요"처럼 이번 회에서 무엇을 알아낼지 먼저 말하기
2. 배경: 어떤 문제였고 기존 방법은 왜 부족했나
3. 핵심 아이디어: 비유 하나 + 구체적 예시 하나
4. 실험: 핵심 숫자 2~3개만, 말로 풀어서
5. 의미와 내 연구와의 연결점 (있을 때)
6. 마무리: 오프닝에서 말한 목표에 답하고, 청취자에게 생각해 볼 질문 하나 + 다음에 읽을 논문 하나

**비판은 따로 장을 두지 않고 본론 곳곳에 녹여요.** review.md의 '비판적 검토', '열린 질문'을 해당 부분(방법·실험 설명 중)에서 두 사람이 바로 짚고 의견을 주고받아요.

**듣기 좋게 만드는 규칙**
- 한 대사는 짧게(대부분 1~3문장). 긴 설명은 상대가 맞장구치거나 끼어들어 끊어 줘요.
- 맞장구·반응("아, 그러니까…", "잠깐만요", "오 그건 몰랐네요")은 넣되 **3~4대사에 한 번 이하**로.
- 목록 낭독, 수식 낭독, 표 낭독 금지. "첫째, 둘째" 대신 대화로 풀어요.
- 숫자는 읽는 형태로("영 점 팔 퍼센트포인트"), 약어는 처음 한 번 풀어서.
- 영어 전문용어는 한국어 발음 표기 + 처음 한 번만 원어(`트랜스포머(Transformer)`) → TTS가 이상하게 읽지 않도록 `tts_text` 필드에는 한글 표기만.
- "이 논문은 ~을 제안합니다" 같은 초록 말투 금지. 놀람, 의심, 깨달음이 대화에 있어야 해요.
- 근거 없는 사실은 만들지 않아요. 논문과 리뷰에 없는 수치는 말하지 않아요.

**출력 형식**
```json
{
  "title": "…",
  "chapters": [{"title": "오프닝", "start_line": 0}, …],
  "lines": [
    {"speaker": "A", "text": "화면 표시용 대사(원어 병기)", "tts_text": "읽기용 대사", "style": "curious"},
    {"speaker": "B", "text": "…", "tts_text": "…", "style": "calm", "pause_after_ms": 300}
  ]
}
```

**작가 → 채우기 → 편집자 → 채우기 → 자동 검사 (2026-12-06 결정)**

> 2026-12-15: 채우기(`script_expander`)와 화자(A) 분량 비율 검사는 없앴어요. 지금 흐름은 작가 → 편집자 → 자동 검사예요(아래는 당시 기록).

```
script_writer ─▶ 분량 < 최소? ─예─▶ script_expander (채우기)
                    │아니오              │
                    ▼                    ▼
              script_editor ◀────────────┘
                    │
              분량 < 최소? ─예─▶ script_expander (다시 채우기)
                    │아니오              │
                    ▼                    ▼
                 자동 검사 ◀──────────────┘
```
- **채우기(`script_expander`) 패스는 작가 뒤·편집 뒤 합쳐서 최대 2번.** 2번 채워도 모자라면 그대로 자동 검사로 넘기고 "분량 부족" 경고를 남겨요(실패로 막지 않음, 제안).
- 분량은 **최소만** 봐요: `tts_text` 합계 최소 10,200자(목표 11,000~12,000자). **자동 검사에는 상한을 두지 않아요.** 오디오는 25분 안팎, 30분을 넘기지 않는 것을 목표로 하고, 속도(`audio.speed`)는 사용자 설정으로 분리해요.
- 채우기 지시: 새 사실을 만들지 말고 논문·리뷰에 있는 내용으로, 얕게 지나간 부분(방법의 직관, 실험 해석, 비판 주고받기)을 더 깊게. 이미 있는 대사는 지우지 않음.
- 편집자: "라디오 PD로서 귀로 들었을 때 어색한 곳, 너무 긴 대사, 반복, 강의처럼 들리는 곳을 고쳐라. **분량을 줄이지 마라**."
- 자동 검사: 최소 글자 수, 가장 긴 대사 길이, 화자 비율(한쪽이 60% 넘으면 다시), 목표 선언 오프닝 존재, 비판 포인트가 본론 여러 곳에 나오는지, JSON 스키마.
- 프롬프트 종류: `script_writer`, `script_expander`, `script_editor` ([prompts](../architecture/prompts.md)). 실험은 POC 이슈 pc-jcl.1.

**품질 맞추기**
- 처음 몇 편은 같은 논문으로 NotebookLM 오디오와 나란히 들어 보고, 거슬린 점을 규칙에 추가해요.
- 좋았던 대본 1~2편을 프롬프트에 **예시(few-shot)** 로 넣으면 말투가 가장 빨리 안정돼요.
- 참고할 오픈소스: Podcastfy, Open Notebook(podcast-creator)의 대화 프롬프트 구조.

## 3. TTS 엔진 후보

한국어 두 화자 대화가 핵심 조건이에요. (2026-12 조사, 한국어 품질은 직접 들어 봐야 함)

### 로컬 (무료, Apple Silicon)

| 엔진 | 한국어 | 두 화자 | 특징 | 판단 |
|------|:--:|:--:|------|------|
| **Qwen3-TTS** (`mlx-audio`) | ✅ 공식 지원 | 대사별로 목소리 바꿔 합성 | 목소리 설계(지시문)·복제, MLX로 실시간보다 빠름, OpenAI 호환 로컬 서버 래퍼 있음 | ★ 로컬 1순위 |
| **CosyVoice 3** (MLX 4bit) | ✅ | 대사별 합성 | 0.5B로 가벼움, 감정·말투 제어 | 2순위, Qwen3와 비교 |
| **VoiceStudio** (앱, `debpalash/VoiceStudio`) | 646개 언어라고 함, 한국어 품질은 미확인 | 다화자 더빙 지원 | 기본 엔진 OmniVoice + 여러 엔진, **로컬 API·CLI·MCP**, 감시 폴더, Homebrew 설치. 앱은 AGPL, 기본 가중치는 비상업(CC-BY-NC) → 개인용은 문제없음 | 엔진 고르기·들어 보기에 좋음, 자동화도 가능 |
| Fish Speech S2 | 다국어 | ✅ 한 번에 다화자 | 대화 생성이 자연스럽다는 평 | 라이선스 확인 필요 |
| VibeVoice (Microsoft) | ❌ 영어·중국어 | ✅ 90분 장편 | 연구용 한정, 한국어 없음 | 제외 |
| MeloTTS / macOS `say`(유나) | ✅ | 대사별 | 기계음에 가까움 | 비교 기준용 |

**지금 쓰는 것 (2026-12-06, POC에서 들어 본 결과)**
- **당분간 Qwen3-TTS.** 도현 목소리는 좋았고 **지윤 목소리는 별로**라 다시 설계해야 해요.
- OmniVoice(VoiceStudio 기본 엔진)는 목소리가 더 좋지만 **느려요.** 속도가 해결되면 다시 비교해요.
- 목표 말투: 두 진행자 모두 **또렷한 진행자 톤**(라디오·팟캐스트 진행자처럼 발음이 분명하고 차분하게). 쓴 목소리 설정은 에피소드의 `made_with.audio.voices`에 남겨요([prompts](../architecture/prompts.md)).

로컬 TTS를 돌리는 곳은 내 Mac이에요. 20분 분량은 Qwen3 기준 대략 실시간 이하라 **수 분~20분 정도**면 될 걸로 봐요. 0단계에서 측정해요.

### 클라우드 (유료, 품질 높음)

| 엔진 | 한국어 | 두 화자 | 한 편(20분, 약 7,000자) 대략 비용 | 비고 |
|------|:--:|:--:|------|------|
| **Gemini TTS** (Flash TTS, multi-speaker) | 70~130개 언어(한국어 공식 확인 필요) | ✅ 대본을 화자 표시로 넣으면 한 번에 두 목소리 | **수백 원 수준** (텍스트 입력 + 오디오 토큰 과금, 2027-01부터 오디오 단가 2배라는 보도) | NotebookLM과 같은 계열 목소리, 비용 대비 가장 유력 |
| **ElevenLabs v3 Text to Dialogue** | ✅ | ✅ | 1,000자당 약 $0.08~0.10 → **약 $0.6~0.7** | 감정 표현 최고 수준, 상위 요금제 필요하다는 말도 있음 |
| OpenAI gpt-4o-mini-tts | ✅ | 대사별 | 저렴 | 말투 지시 가능 |
| Edge TTS (비공식, 무료) | ✅ (선희·인준 등) | 대사별 | 0 | 공식 API 아님, 깨질 수 있음 |
| 네이버 클로바 보이스 / 타입캐스트 | ✅ 한국어 특화 | 대사별 | 요금제별 | 한국어 억양은 강점 |

> 참고: 클라우드 TTS는 **LLM이 아니라 음성 합성**만 서버에서 하는 거라, "서버에서 Claude를 돌려 API 비용을 내는" 것과는 달라요. 한 편 수백 원~천 원 수준이라 쓸 만해요. 다만 0원을 원하면 로컬만으로도 갈 수 있어요.

## 4. 추천 조합

1. **기본**: 리뷰 Claude → 대본 Codex(심층분석 형식 + 편집 패스) → **Qwen3-TTS 로컬**(두 진행자 모두 또렷한 진행자 톤) → ffmpeg
2. **품질 비교군**: 같은 대본을 **Gemini TTS multi-speaker**로도 한 번 만들어 들어 보기
3. **최고 품질**: NotebookLM (되는 동안)
4. 0단계에서 논문 1편으로 세 가지를 나란히 듣고, 기본값을 정해요. 화면에서 에피소드마다 "어떤 방식으로 만들었는지"를 표시하고 평점을 받아 계속 비교해요.

## 5. 후처리 (ffmpeg)

- 대사 사이 기본 쉼 250ms, 화자가 바뀔 때 350ms, 장 사이 800ms
- `loudnorm`으로 -16 LUFS (팟캐스트 표준)
- 짧은 인트로·아웃트로 효과음(선택)
- 챕터 마커를 m4a에 넣고, `script.md`(대본)와 자막(`.vtt`)도 같이 저장 → 앱에서 대본을 보면서 듣기

## 출처

- [VoiceStudio (debpalash)](https://github.com/debpalash/VoiceStudio)
- [mlx-audio](https://github.com/Blaizzy/mlx-audio), [qwen3-tts-mlx](https://github.com/suckerfish/qwen3-tts-mlx), [CosyVoice3 MLX](https://huggingface.co/aitytech/CosyVoice3-0.5B-MLX-4bit/blob/main/README.md)
- [microsoft/VibeVoice](https://github.com/microsoft/VibeVoice)
- [Best Open-Source TTS 2026 (BentoML)](https://www.bentoml.com/blog/exploring-the-world-of-open-source-text-to-speech-models)
- [TTS API pricing 2026 (tokencost)](https://tokencost.app/blog/tts-api-pricing-2026), [ElevenLabs vs Gemini TTS](https://ttscompared.com/elevenlabs-vs-gemini-tts/)
- [Podcastfy](https://github.com/TypesetIO/podcastfy), [Open Notebook 리뷰](https://dev.to/andrew-ooo/open-notebook-review-self-hosted-notebooklm-alternative-1210)
