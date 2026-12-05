# 오디오 POC: Codex 대본 + 로컬 TTS로 NotebookLM을 대신할 수 있나

논문 1편(LREC 2024 SPOTTER)과 Claude 리뷰로 **두 진행자 한국어 팟캐스트**를 만들어, NotebookLM 오디오와 나란히 들어 보기 위한 POC예요. 설계 배경은 `docs/` 의 "NotebookLM 없이 팟캐스트 만들기" 문서.

## 들어 볼 파일 (`poc/out/`, git에 안 올라감)

| 파일 | 내용 |
|---|---|
| `excerpt-qwen3.m4a`, `excerpt-omnivoice.m4a` | 같은 1분 구간(핵심 아이디어 장 시작) — **빠른 A/B용** |
| `episode-qwen3.m4a` | 전체 12.1분 |
| `episode-omnivoice.m4a` | 전체 12.8분 |
| `script.md` / `script.json` | 대본 (읽기용 / TTS용) |

목소리는 두 엔진 모두 같아요: 지윤(A) = Qwen3 내장 한국어 여성 'Sohee', 도현(B) = Qwen3 VoiceDesign으로 만든 한국어 남성. 참조 음성은 `out/voices/`.

## 다시 만들기

```bash
cd poc
mkdir -p inputs && cp <논문>.pdf inputs/paper.pdf && cp <리뷰>.md inputs/review.md
./gen_script.sh                          # Codex: 작가 패스 → 편집 패스 → 자동 검사, out/script.json + script.md
uv run python tts.py qwen3               # out/episode-qwen3.m4a
uv run python tts.py qwen3 --excerpt     # out/excerpt-qwen3.m4a (1분)
uv run python tts.py omnivoice           # out/episode-omnivoice.m4a
uv run python tts.py omnivoice --excerpt
```

- 대사별 wav는 `out/lines-<engine>/`에 캐시돼요. 대본을 바꾸면 그 폴더를 지우고 다시 돌려요.
- 시스템 설치 없음: ffmpeg 대신 Python(`pyloudnorm`)으로 -16 LUFS 맞추고 macOS 내장 `afconvert`로 m4a(AAC 64kbps) 인코딩.
- 모델은 처음 실행 때 Hugging Face에서 자동으로 받아요(Qwen3-TTS 1.7B ×3: CustomVoice·Base·VoiceDesign, OmniVoice 1개).
- 쉼: 화자 바뀔 때 350ms, 장 사이 800ms, 대본의 `pause_after_ms`가 더 길면 그 값.

## 파일

- `prompts/script-writer.md`, `prompts/script-editor.md` — 대본 작가·편집자 프롬프트 (등장인물, 구성 6장, 듣기 규칙, `text`/`tts_text`, JSON 스키마)
- `gen_script.sh` — `codex exec`로 두 패스 실행 (PDF는 `pdftotext` 텍스트로 넘김)
- `check_script.py` — 자동 검사(총 글자 수, 가장 긴 대사, 화자 비율, 비판 장, `tts_text`에 영어·숫자 금지, 같은 화자 연속 금지) + `script.md` 생성
- `tts.py` — TTS, 쉼, 음량 맞추기, m4a

## 측정 (2026-12-05, M-series 32GB)

| 단계 | 시간 | 비고 |
|---|---|---|
| Codex 작가 패스 | 3.5분 | 98~100대사, 검사 통과 |
| Codex 편집 패스 | 3.4분 | 두 패스 합쳐 Codex 5시간 창 4%, 주간 1% |
| Qwen3-TTS 전체 | 12.7분 생성 → 12.1분 오디오 (RTF 1.05) | + 모델 로드 약 1.5분 |
| OmniVoice 전체 | 18.4분 생성 → 12.8분 오디오 (RTF 1.43) | |

Claude 사용량: 이 POC 세션 전체(프롬프트 설계, 도구 작성, 검증)로 주간 약 3%p.

## 발음 자동 검사 (Whisper large-v3로 다시 받아 적기)

사람이 듣기 전에 **말이 제대로 나왔는지**만 기계로 확인했어요. 대사별 `tts_text`와 Whisper 받아쓰기의 글자 일치율:

| 엔진 | 평균 일치 | 실제 발음 오류로 보이는 것 |
|---|---|---|
| Qwen3 | 97.6% | "이너 서클 인물"이 "임무"로 받아 적힘 1건(OmniVoice도 같음). 나머지 낮은 점수는 Whisper 쪽 문제(끝에 "자막 제공…" 환각, 숫자를 아라비아 숫자로 적음, "새/세", "아이/I" 같은 동음) |
| OmniVoice | 97.9% | 뚜렷한 오류 없음. Qwen3와 같은 "임무" 1건(두 엔진 공통이라 Whisper 쪽일 수도). 낮은 점수는 같은 종류의 Whisper 환각(문장 반복, 자막 문구)이고 실제 길이는 정상 |

- 영어 용어(스포터, 이너 서클, 아우터 서클, 컨벤션, 코퍼스, 파일럿)는 `tts_text`에 한글로 적었고 두 엔진 모두 그대로 읽혀요. 대본에서 영어가 섞인 채 TTS에 들어가는 경우는 없어요(검사로 막음).
- 대사가 반복되거나 늘어지는(루프) 현상: 대사 길이/글자 비율로 봤을 때 두 엔진 모두 없음.

## 내 청취 노트 (솔직하게)

**저는 소리를 직접 들을 수 없어요.** 아래는 측정으로 알 수 있는 것과, 사용자가 들으며 확인할 것이에요.

- **억양·자연스러움**: 기계로 판단 불가. 사용자가 1분 발췌본 두 개를 먼저 들어 보세요.
- **도현(남성) 목소리**: Qwen3에 한국어 남성 기본 목소리가 없어서, 한국어 지시문으로 만든 목소리를 복제했어요. 외국인 억양이 들리면 이 부분 문제예요.
- **말투 지시**: Qwen3에서 지윤은 대사마다 `style`(놀람, 의심 등)을 지시문으로 넣었지만, 도현은 복제 모델이라 지시문을 못 넣어요 → 도현이 더 단조롭게 들릴 수 있어요. OmniVoice는 둘 다 지시문 없음.
- **OmniVoice 말 속도**: 대사 길이를 글자 수로 미리 정하는 방식이라 글자당 시간이 거의 일정해요(최대·최소 차이 ±13%, Qwen3는 ±50%). 말 빠르기 변화가 적어 **덜 대화 같게** 들릴 가능성이 있어요.
- **의문문**: Whisper가 "?"로 끝나는 대사 여러 개를 "."로 적었어요. 물음 억양이 약하다는 신호일 수 있어요(Whisper 문장부호는 믿을 만하지 않으니 들어서 확인).
- **턴 주고받기**: 대사 사이 쉼은 고정값(350ms)이라 끼어들기·겹침은 없어요. NotebookLM과 가장 크게 다를 부분.
- **분량**: 대본은 약 5,100자로 1분 350자 기준 14.6분 예상이었지만 실제 TTS가 더 빨라 12~13분. 15~20분을 원하면 대본 목표를 6,500~8,000자로 올려야 해요(1분 약 420자).

## 다음에 해 볼 것

1. 사용자가 1분 발췌본 A/B → 나은 엔진 고르기, NotebookLM과 비교해 거슬린 점을 `prompts/`의 규칙에 추가.
2. **Gemini TTS multi-speaker** (API 키 필요): 대화 전체를 한 번에 넣어 두 목소리로 합성 → 턴 주고받기 자연스러움이 로컬과 가장 다를 부분. 비용 한 편 수백 원 수준.
3. 도현 목소리를 남성 한국어 녹음(예: 직접 녹음 10초)으로 복제해 억양 문제 제거.
4. 대본 분량 상향(위 참고), 쉼을 대사 성격에 따라 다르게(맞장구 뒤 짧게, 질문 뒤 길게).
5. CosyVoice 3(MLX)는 mlx-audio에 없어 이번엔 제외 — 별도 패키지가 필요해요.
