"""Voice a script line by line, join with pauses, normalize to -16 LUFS, save m4a.

Usage:
  uv run python tts.py qwen3                                   # out/script.json -> out/episode-qwen3.m4a
  uv run python tts.py omnivoice --excerpt                     # ~1 min from the 2nd chapter -> out/excerpt-omnivoice.m4a
  uv run python tts.py qwen3 --script out/script-deepdive.json # -> out/episode-qwen3-deepdive.m4a

Voices (v2, after the first listen): both hosts are designed once with Qwen3 VoiceDesign in a
clear podcast-host tone (out/voices-v2/A.wav, B.wav), then every line is cloned from them by
Qwen3 Base or OmniVoice, so an engine A/B compares engines, not voices.
v1 (first episodes, out/voices/): A was the preset 'sohee' + per-line style instruct; the user
found it weak ("student-like"), while the designed+cloned B was clear.
Per-line wavs are cached in out/lines-<engine><suffix>/.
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
VOICES = OUT / "voices-v2"
REF_TEXT = {
    "A": "안녕하세요, 지윤입니다. 오늘 여러분이랑 같이 파고들 자료는 로봇과 사람이 대화하면서 서로의 표현을 어떻게 맞춰 가는지에 대한 연구예요.",
    "B": "안녕하세요, 도현입니다. 오늘은 로봇이랑 사람이 서로를 어떻게 부르게 되는지, 그 얘기를 좀 해 보려고 해요. 생각보다 재밌는 결과가 나왔거든요.",
}
DESIGN = {  # B kept from v1 (user liked it); A redesigned to match it as a peer host
    "A": "삼십대 한국인 여성. 서울 표준어. 또렷하고 안정적인 중음, 라디오 팟캐스트 진행자처럼 자신감 있고 편안한 대화체. 너무 빠르지 않게.",
    "B": "삼십대 한국인 남성. 서울 표준어. 차분하고 따뜻한 중저음, 팟캐스트 진행자처럼 편안한 대화체. 너무 빠르지 않게.",
}
QWEN = "mlx-community/Qwen3-TTS-12Hz-1.7B-{}-bf16"
GAP_MS, CHAPTER_MS, EXCERPT_S = 350, 800, 60


def audio(results):
    return np.concatenate([np.array(r.audio, dtype=np.float32) for r in results])


def make_voices():
    # Delete a file in out/voices-v2/ to redesign that voice; listen before a full render.
    missing = [s for s in "AB" if not (VOICES / f"{s}.wav").exists()]
    if not missing:
        return
    VOICES.mkdir(parents=True, exist_ok=True)
    m = load_model(QWEN.format("VoiceDesign"))
    for s in missing:
        sf.write(VOICES / f"{s}.wav", audio(m.generate_voice_design(
            text=REF_TEXT[s], language="Korean", instruct=DESIGN[s])), SR)


def qwen3():
    base = load_model(QWEN.format("Base"))

    def say(line):  # shortcut: Base cloning takes no style instruct, so line["style"] is unused for now
        s = line["speaker"]
        return audio(base.generate(text=line["tts_text"], ref_audio=str(VOICES / f"{s}.wav"),
                                   ref_text=REF_TEXT[s], language="Korean"))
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
    path = Path(sys.argv[sys.argv.index("--script") + 1]) if "--script" in sys.argv else OUT / "script.json"
    script, suffix = json.load(open(path)), path.stem.removeprefix("script")  # "" or "-deepdive"
    lines, starts = script["lines"], {c["start_line"]: c["title"] for c in script["chapters"]}
    idx = range(len(lines))
    if excerpt:  # ~1 min from the 2nd chapter (past the greeting): both voices + English terms
        first = script["chapters"][1]["start_line"]
        n, chars = first, 0
        while chars < EXCERPT_S * 6.4 and n < len(lines):  # ~6.4 tts chars/s measured on Qwen3
            chars += len(lines[n]["tts_text"])
            n += 1
        idx = range(first, n)

    make_voices()
    say = {"qwen3": qwen3, "omnivoice": omnivoice}[engine]()
    cache = OUT / f"lines-{engine}{suffix}"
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
    name = f"{'excerpt' if excerpt else 'episode'}-{engine}{suffix}"
    wav = OUT / f"{name}.wav"
    sf.write(wav, ep, SR)
    subprocess.run(["afconvert", "-f", "m4af", "-d", "aac", "-b", "64000", wav, OUT / f"{name}.m4a"], check=True)
    wav.unlink()
    dur = len(ep) / SR
    print(f"{name}.m4a: {dur / 60:.1f} min audio, {gen_s / 60:.1f} min to generate new lines "
          f"(RTF {gen_s / dur:.2f})")


if __name__ == "__main__":
    main()
