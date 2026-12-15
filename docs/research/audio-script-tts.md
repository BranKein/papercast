# 팟캐스트 만들기 (대본 + TTS)

NotebookLM·Gemini는 쓰지 않아요(2026-12-06 사용자 결정, [조사 기록](notebooklm.md)은 참고용). **대본 쓰기와 음성 합성을 따로 하는 경로**가 유일한 오디오 방식이에요.

```
paper.txt + review.md
   │
   ▼  ① 대본 작가 `script_writer` (기본 Codex, 폴백 Claude, 로컬 CLI)
script.json 초안 ── 대사 목록 (화자 A·B, text, tts_text, style, 장, 비판 표시)
   │
   ▼  ② 대본 편집 `script_editor` (같은 엔진: 입말 교정 + 자동 검사 FAIL 수정)
   │     └ 편집 결과를 자동 검사 → FAIL이면 같은 엔진 재시도(최대 3번), 분량만 모자라면 `script_short` 경고로 통과
script.json + script.md (대본·자막)
   │
   ▼  ③ TTS (로컬: Qwen3-TTS 기본 / Supertonic 3, 줄마다 합성하고 캐시)
줄별 wav
   │
   ▼  ④ 이어 붙이기 (줄·장·문장 사이 쉼, 필요하면 `audio.speed`로 속도 조절) → m4a
episode.m4a + timings.json (줄별 시작·끝 시각)
```

코드에서는 `AudioBackend` 인터페이스 하나로 감싸고, 구현은 `ScriptTTSBackend(script_writer, tts_engine)`뿐이에요. 단계 구현은 `worker/src/papercast/stages/script.py`·`audio.py`, 검사는 `script_check.py`예요(2026-12-16에 코드와 대조).

---

## 1. 대본 작가: Codex vs Claude

| | Codex (`codex exec`) | Claude (`claude -p`) |
|---|---|---|
| 사용량 | ChatGPT Plus 쪽 → **Claude 사용량을 안 씀** | Claude 구독 |
| 실행 | 로컬 CLI, 무인 실행 가능 | 로컬 CLI, 무인 실행 가능 |
| 기본 역할 | **대본 쓰기·편집**(`script_writer`·`script_editor`) | **리뷰 쓰기**(`review`) |

→ 설정 기본값은 리뷰 Claude(폴백 Codex), 대본 작가·편집자 Codex(폴백 Claude)예요(`config.py` `_default_engines`). 단계마다 설정에서 바꿀 수 있고([engines](../architecture/engines.md)), 엔진이 한도에 막히면 폴백으로 넘어가요.
논문은 PDF를 직접 읽히지 않고 `paper.txt`(PDF에서 뽑은 텍스트)를 프롬프트에 넣어요(최대 `MAX_PAPER_CHARS`, 넘으면 자르고 `paper_truncated` 경고). 리뷰 `review.md`도 같이 넣어요.

## 2. 듣기 좋은 대본을 쓰게 하는 프롬프트 설계

프롬프트 원본은 백엔드이고 저장소의 `worker/prompts/script_writer.md`·`script_editor.md`가 처음 값이에요([prompts](../architecture/prompts.md)). 2026-12-15에 다시 설계했어요(프롬프트 세션 pc-i82). 아래는 그 요약이고, 숫자는 프롬프트·`script_check.py` 기준이에요.

**듣는 사람과 등장인물**
- 듣는 사람은 "사용자님" 한 명이에요. 논문을 골라 큐에 넣었지만 아직 읽지 않았고 분야 전문가도 아니에요. 대본 안에서 사용자님은 늘 **2인칭으로 부르는 상대**예요.
- **A = 안내자 릴리**: 논문과 리뷰를 읽고 온 사람. 설명하고 숫자를 풀고 근거를 대요.
- **B = 질문자 제임스**: 사용자님 대신 처음 듣는 사람. 자기 경험, 엉뚱한 추측, 감탄, 끊고 묻기, 자기 말로 줄여 확인, 비유, 이상한 점 짚기로 대본의 재미를 만들어요. 한 편에 몇 번은 역할이 뒤집혀요.
- 화자는 `A`/`B`가 번갈아 나와야 해요(같은 화자가 연달아 나오면 FAIL). 둘 다 해요체 구어.

**이야기 순서 (`chapter`, 이 순서대로)**
1. `오프닝`: 사용자님을 부르며 일상 장면 하나를 그리고, 그다음에 논문을 짧게 소개
2. `주장`, 3. `결과`, 4. `반격`(리뷰의 비판을 본론으로): 논문 목차가 아니라 궁금해지는 순서
5. `큰 그림`, 6. `마무리`: **마지막 줄은 사용자님을 부르는 열린 질문(`?`로 끝)**
- 구간 이름에 "비판"을 넣지 않아요. 비판은 `critique: true`로 표시하고 여러 장에 퍼뜨려요.

**숫자와 길이**
- `tts_text` 합계: 프롬프트 목표 **10,800~11,500자**(25분 안팎), 검사는 **최소 10,200자**만 보고 **상한은 없어요**(2026-12-11 결정, 속도는 `audio.speed`로 분리). 프롬프트는 12,000자를 넘기지 말라고 해요.
- 짧은 줄(25자 이하)은 전체의 25% 이상, 100자를 넘는 줄은 한 편에 최대 3줄, 80자 넘는 줄이 연달아 나오지 않게. 검사는 줄 최대 180자만 봐요.
- 숫자는 귀로 들을 몇 개만, 무엇과 견주는지 먼저 말하고 일상어로 풀어요. 새 사실은 만들지 않아요.

**출력 형식**
```json
{
  "title": "…",
  "lines": [
    {"speaker": "A", "text": "화면 표시용 대사", "tts_text": "읽기용 대사(한글·기본 문장부호만)", "style": "warm", "chapter": "오프닝"},
    {"speaker": "B", "text": "…", "tts_text": "…", "style": "skeptical", "critique": true, "chapter": "반격", "pause_after_ms": 300}
  ]
}
```
- `chapter`가 바뀌는 줄에서 일꾼이 `chapters[{title,start_line}]`를 계산해 채워요(`fill_start_lines`). `style`은 8가지(calm·curious·excited·surprised·skeptical·amused·thoughtful·warm). `tts_text`는 한글·공백·`. , ? ! … ~`만 허용.

**작가 → 편집자 → 자동 검사 (2026-12-15 기준)**
- 채우기(`script_expander`)와 화자 분량 비율 검사는 없앴어요(사용자 결정, 오디오를 들어 본 뒤).
- **작가**가 초안을 쓰면 JSON 형식만 먼저 확인해요(깨지면 같은 엔진 재시도, 최대 3번).
- **편집자**는 대본과 자동 검사 리포트(`check_report`)를 받아 입말로 고치고 FAIL을 모두 고쳐요. 의미·`critique`·구조·길이(±5%)는 건드리지 않아요. 편집 결과를 다시 검사해요.
- **자동 검사**(`script_check.check`): 스키마, 최소 글자 수, 줄 최대 180자, 비판 줄 6개 이상이 서로 다른 장 3곳 이상, "사용자님" 4~8번, 마지막 줄이 사용자님을 부르는 질문, 장 구성(오프닝·본론 3~5·큰 그림·마무리, "비판" 이름의 장 금지), `chapter` 시작 줄 오름차순, 화자·`style` 값, `tts_text` 문자, 같은 화자 연속 금지. 분량 부족만 걸리면 실패하지 않고 `script_short` 경고를 남기고 저장해요. 그 밖의 FAIL이 남으면 단계가 실패하고 마지막 초안은 `script.draft.json`에 남아요.
- 프롬프트 종류는 `script_writer`, `script_editor` 둘이에요.

**품질 맞추기**
- 처음 몇 편은 직접 들어 보고, 거슬린 점을 규칙(프롬프트)에 추가해요.
- 좋았던 대본 1~2편을 프롬프트에 **예시(few-shot)** 로 넣으면 말투가 가장 빨리 안정돼요(미정, 아직 안 넣음).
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

**지금 쓰는 것 (2026-12-16, 코드 기준)**
- 설정 `audio.backend`는 **`qwen3`(기본) 또는 `supertonic`**(테스트용 `fake`도 있음). 둘 다 로컬이고, 줄마다 합성해 캐시하고, 한 줄 안에서도 문장마다 따로 합성해 사이에 쉼을 넣어요(2026-12-10 Supertonic 3 채택, [decisions](../product/decisions.md)).
- **Qwen3-TTS**(`mlx-community/Qwen3-TTS-12Hz-1.7B-Base-bf16`, 한국어 고정): 목소리 복제. 기준 음성은 `<데이터 폴더>/voices/A.wav`·`B.wav`(없으면 저장소에 든 기본 음성을 복사하고, 그것도 없으면 VoiceDesign 지시문으로 만들어 저장). 화자별 첫 줄을 기준에 붙여 목소리가 흔들리지 않게 해요. 줄마다 -16 LUFS로 음량을 맞춰요. 줄의 `style`은 이 방식에서 반영되지 않아요.
- **Supertonic 3**(ONNX, 모델 약 400 MB를 첫 실행에 내려받음): 목소리 고정. A=릴리(`F2`), B=제임스(`M2`), 한국어, 합성 속도 1.0. 음량 정규화는 하지 않아요.
- 합성 속도(`audio.speed`, 0.80~1.50배, 기본 1.0)는 합성이 아니라 **전체를 이어 붙인 뒤** ffmpeg `atempo`로 한 번 적용해요(1.0이 아니면 ffmpeg 필요). 데스크톱 설정 > 목소리(TTS)에서 엔진·속도를 고르고 샘플을 들어 볼 수 있어요(`tts-sample`).
- OmniVoice·CosyVoice 등은 2026-12-06 POC 비교 기록이에요(OmniVoice는 목소리가 더 낫지만 느림, RTF 1.43 vs Qwen3 1.05, [poc](../../poc/README.md)). 제품에는 안 들어갔어요.

로컬 TTS를 돌리는 곳은 내 Mac이에요. POC에서 Qwen3-TTS는 12.1분 오디오를 12.7분에 만들었어요(RTF 1.05, 모델 로드 별도 약 1.5분). 25분 안팎 에피소드의 실측은 아직 없어서 **미정**이에요.

### 클라우드 (유료, 품질 높음)

| 엔진 | 한국어 | 두 화자 | 한 편(20분, 약 7,000자) 대략 비용 | 비고 |
|------|:--:|:--:|------|------|
| **ElevenLabs v3 Text to Dialogue** | ✅ | ✅ | 1,000자당 약 $0.08~0.10 → **약 $0.6~0.7** | 감정 표현 최고 수준, 상위 요금제 필요하다는 말도 있음 |
| OpenAI gpt-4o-mini-tts | ✅ | 대사별 | 저렴 | 말투 지시 가능 |
| Edge TTS (비공식, 무료) | ✅ (선희·인준 등) | 대사별 | 0 | 공식 API 아님, 깨질 수 있음 |
| 네이버 클로바 보이스 / 타입캐스트 | ✅ 한국어 특화 | 대사별 | 요금제별 | 한국어 억양은 강점 |

> 참고: 클라우드 TTS는 **LLM이 아니라 음성 합성**만 서버에서 하는 거라, "서버에서 Claude를 돌려 API 비용을 내는" 것과는 달라요. 한 편 수백 원~천 원 수준이라 쓸 만해요. 다만 0원을 원하면 로컬만으로도 갈 수 있어요.

## 4. 추천 조합

1. **기본**: 리뷰 Claude → 대본 작가·편집자 Codex(폴백 Claude) → **Qwen3-TTS 로컬**(또는 Supertonic 3) → m4a.
2. 클라우드 TTS는 제품 선택지가 아니라 조사 기록이에요(제외 결정). 품질을 비교해 보고 싶을 때만 참고해요.
3. 엔진 비교는 설정 > 목소리(TTS)의 [샘플 듣기]와 라이브러리 '다른 버전으로 만들기'(엔진·모델을 바꿔 같은 논문의 새 에피소드)로 해요. 평점은 받지 않아요(2026-12-15 결정).

## 5. 후처리와 쉼 규칙 (코드 `stages/audio.py`)

- 줄 사이 쉼: **450ms + 앞 줄 `tts_text` 글자 수 × 8ms, 최대 1,100ms**(긴 줄 뒤일수록 길게). 장이 바뀌는 줄 앞은 **1,200ms**. 줄에 `pause_after_ms`가 있고 계산값보다 크면 그 값을 써요.
- 한 줄 안 문장 사이(문장은 `. ? ! …` 뒤에서 나누고 6자 미만 조각은 다음 문장에 붙임): **400ms + 앞 문장 글자 수 × 20ms, 최대 1,000ms**. 두 백엔드 공통.
- 음량은 Qwen3만 줄마다 -16 LUFS(`pyloudnorm`)로 맞춰요. 이어 붙인 전체에 `loudnorm`은 걸지 않아요.
- 24 kHz 모노 PCM으로 이어 붙인 뒤 AAC 64 kbps m4a로 변환해요(`afconvert`, 없으면 `ffmpeg`).
- 같이 만드는 것: `script.md`(대본·자막, 장 제목 포함)와 `timings.json`(줄별 시작·끝 시각, 설정한 속도로 나눈 값). 챕터 마커를 m4a에 넣거나 `.vtt`를 만들지는 않아요. 앱은 `timings.json`으로 대본을 따라가요.
- 인트로·아웃트로 효과음은 없어요.

## 출처

- [VoiceStudio (debpalash)](https://github.com/debpalash/VoiceStudio)
- [mlx-audio](https://github.com/Blaizzy/mlx-audio), [qwen3-tts-mlx](https://github.com/suckerfish/qwen3-tts-mlx), [CosyVoice3 MLX](https://huggingface.co/aitytech/CosyVoice3-0.5B-MLX-4bit/blob/main/README.md)
- [microsoft/VibeVoice](https://github.com/microsoft/VibeVoice)
- [Best Open-Source TTS 2026 (BentoML)](https://www.bentoml.com/blog/exploring-the-world-of-open-source-text-to-speech-models)
- [TTS API pricing 2026 (tokencost)](https://tokencost.app/blog/tts-api-pricing-2026)
- [Podcastfy](https://github.com/TypesetIO/podcastfy), [Open Notebook 리뷰](https://dev.to/andrew-ooo/open-notebook-review-self-hosted-notebooklm-alternative-1210)
