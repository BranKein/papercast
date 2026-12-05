"""Voice out/script.json line by line, join with pauses, normalize to -16 LUFS, save m4a.

Usage:
  uv run python tts.py qwen3              # full episode -> out/episode-qwen3.m4a
  uv run python tts.py omnivoice --excerpt  # ~1 min from '핵심 아이디어' -> out/excerpt-omnivoice.m4a

Voices: A(지윤) and B(도현) come from two reference clips made once with Qwen3-TTS
(out/voices/A.wav = preset 'sohee', B.wav = VoiceDesign Korean male). Qwen3 voices A with
the preset + per-line style instruct and clones B; OmniVoice clones both, so the A/B
compares engines, not voices. Per-line wavs are cached in out/lines-<engine>/.
"""
import json
import subprocess
import sys
import time
from pathlib import Path

import numpy as np
import pyloudnorm
import soundfile as sf
from mlx_audio.tts.utils import load_model

SR = 24000
OUT = Path(__file__).parent / "out"
VOICES = OUT / "voices"
REF_TEXT = {
    "A": "안녕하세요, 지윤이에요. 오늘 논문 진짜 재밌어요. 읽으면서 계속 그래서 어떻게 됐는데 하고 물어보고 싶었거든요.",
    "B": "안녕하세요, 도현입니다. 오늘은 로봇이랑 사람이 서로를 어떻게 부르게 되는지, 그 얘기를 좀 해 보려고 해요. 생각보다 재밌는 결과가 나왔거든요.",
}
B_DESIGN = "삼십대 한국인 남성. 서울 표준어. 차분하고 따뜻한 중저음, 팟캐스트 진행자처럼 편안한 대화체. 너무 빠르지 않게."
STYLE = {  # Qwen3 CustomVoice instruct per script style
    "calm": "차분하고 편안한 대화체로 말해요.",
    "curious": "궁금해서 묻는 듯한, 호기심 있는 말투로 말해요.",
    "excited": "신나고 들뜬 목소리로 말해요.",
    "surprised": "깜짝 놀란 말투로 말해요.",
    "skeptical": "조금 의심스럽다는 듯 갸웃하는 말투로 말해요.",
    "amused": "살짝 웃음기 있는 말투로 말해요.",
    "thoughtful": "생각하면서 천천히 말해요.",
    "warm": "따뜻하고 친근한 말투로 말해요.",
}
QWEN = "mlx-community/Qwen3-TTS-12Hz-1.7B-{}-bf16"
GAP_MS, CHAPTER_MS, EXCERPT_S = 350, 800, 60


def audio(results):
    return np.concatenate([np.array(r.audio, dtype=np.float32) for r in results])


def make_voices():
    if (VOICES / "B.wav").exists():
        return
    VOICES.mkdir(parents=True, exist_ok=True)
    m = load_model(QWEN.format("CustomVoice"))
    sf.write(VOICES / "A.wav", audio(m.generate_custom_voice(
        text=REF_TEXT["A"], speaker="sohee", language="Korean", instruct=STYLE["warm"])), SR)
    m = load_model(QWEN.format("VoiceDesign"))
    sf.write(VOICES / "B.wav", audio(m.generate_voice_design(
        text=REF_TEXT["B"], language="Korean", instruct=B_DESIGN)), SR)


def qwen3():
    custom, base = load_model(QWEN.format("CustomVoice")), load_model(QWEN.format("Base"))

    def say(line):
        if line["speaker"] == "A":
            return audio(custom.generate_custom_voice(
                text=line["tts_text"], speaker="sohee", language="Korean", instruct=STYLE[line["style"]]))
        return audio(base.generate(text=line["tts_text"], ref_audio=str(VOICES / "B.wav"),
                                   ref_text=REF_TEXT["B"], language="Korean"))
    return say


def omnivoice():
    m = load_model("mlx-community/OmniVoice-bfloat16")

    def say(line):
        s = line["speaker"]
        return audio(m.generate(text=line["tts_text"], language="ko",
                                ref_audio=str(VOICES / f"{s}.wav"), ref_text=REF_TEXT[s]))
    return say


def trim(a, thresh=0.01, keep=int(0.05 * SR)):
    loud = np.flatnonzero(np.abs(a) > thresh)
    return a[max(0, loud[0] - keep): loud[-1] + keep] if len(loud) else a


def main():
    engine, excerpt = sys.argv[1], "--excerpt" in sys.argv
    script = json.load(open(OUT / "script.json"))
    lines, starts = script["lines"], {c["start_line"]: c["title"] for c in script["chapters"]}
    idx = range(len(lines))
    if excerpt:  # ~1 min from the core-idea chapter: both voices + English terms
        first = next(c["start_line"] for c in script["chapters"] if c["title"] == "핵심 아이디어")
        n, chars = first, 0
        while chars < EXCERPT_S * 6.4 and n < len(lines):  # ~6.4 tts chars/s measured on Qwen3
            chars += len(lines[n]["tts_text"])
            n += 1
        idx = range(first, n)

    make_voices()
    say = {"qwen3": qwen3, "omnivoice": omnivoice}[engine]()
    cache = OUT / f"lines-{engine}"
    cache.mkdir(exist_ok=True)
    t0, parts = time.time(), []
    for i in idx:
        f = cache / f"{i:03d}.wav"
        if not f.exists():
            sf.write(f, trim(say(lines[i])), SR)
            print(f"{i + 1}/{len(lines)} {time.time() - t0:.0f}s", flush=True)
        if parts:
            gap = CHAPTER_MS if i in starts else GAP_MS
            gap = max(gap, lines[i - 1].get("pause_after_ms", 0))
            parts.append(np.zeros(int(gap * SR / 1000), np.float32))
        a, sr = sf.read(f, dtype="float32")
        assert sr == SR, f"{f}: {sr} Hz"
        parts.append(a)
    gen_s = time.time() - t0

    ep = np.concatenate(parts)
    ep = pyloudnorm.normalize.loudness(ep, pyloudnorm.Meter(SR).integrated_loudness(ep), -16.0)
    ep /= max(1.0, np.abs(ep).max() / 0.98)  # shortcut: peak scale instead of a limiter; fine for speech
    name = f"{'excerpt' if excerpt else 'episode'}-{engine}"
    wav = OUT / f"{name}.wav"
    sf.write(wav, ep, SR)
    subprocess.run(["afconvert", "-f", "m4af", "-d", "aac", "-b", "64000", wav, OUT / f"{name}.m4a"], check=True)
    wav.unlink()
    dur = len(ep) / SR
    print(f"{name}.m4a: {dur / 60:.1f} min audio, {gen_s / 60:.1f} min to generate new lines "
          f"(RTF {gen_s / dur:.2f})")


if __name__ == "__main__":
    main()
