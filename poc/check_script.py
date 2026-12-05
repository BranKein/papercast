"""Check a script.json against the prompt rules; optionally write a readable script.md.

Usage: python check_script.py out/script.json [--md out/script.md] [--deepdive]
Exit 1 if a hard rule fails.
"""
import json
import re
import sys

NAMES = {"A": "지윤", "B": "도현"}
STYLES = {"calm", "curious", "excited", "surprised", "skeptical", "amused", "thoughtful", "warm"}
MIN_DEEP = 8400  # 20 min of audio at the measured Qwen3 rate (~420 tts chars/min); no upper bound
BAD_TTS = re.compile(r"[^가-힣\s.,?!…~]")


def check(s, deep=False):
    lines, chapters = s["lines"], s["chapters"]
    tts = [l["tts_text"] for l in lines]
    total = sum(map(len, tts))
    a_chars = sum(len(l["tts_text"]) for l in lines if l["speaker"] == "A")
    longest = max(tts, key=len)
    errors = []
    lo, hi = (MIN_DEEP, float("inf")) if deep else (5000, 7700)
    if not lo <= total <= hi:
        errors.append(f"total {total} chars, want {lo}-{hi}" + (f" ({lo - total} short)" if total < lo else ""))
    if len(longest) > 180:
        errors.append(f"line over 180 chars: {longest[:40]}…")
    if not (0.40 <= a_chars / total <= 0.60 if deep else a_chars / total >= 0.30):
        errors.append(f"A (지윤) has {a_chars / total:.0%} of chars")
    if deep:
        crit = [i for i, l in enumerate(lines) if l.get("critique")]
        crit_ch = {max(c["start_line"] for c in chapters if c["start_line"] <= i) for i in crit}
        you = sum(t.count("여러분") for t in tts)
        titles = [c["title"] for c in chapters]
        if len(crit) < 6 or len(crit_ch) < 3:
            errors.append(f"critique lines {len(crit)} in {len(crit_ch)} chapters, want >= 6 in >= 3")
        if not 4 <= you <= 8:
            errors.append(f"'여러분' {you} times, want 4-8")
        if not ("여러분" in tts[-1] and tts[-1].rstrip().endswith("?")):
            errors.append("last line is not a question to the listener")
        if titles[0] != "오프닝" or titles[-2:] != ["큰 그림", "마무리"] or not 3 <= len(titles) - 3 <= 5:
            errors.append(f"chapters should be 오프닝, 3-5 topics, 큰 그림, 마무리: {titles}")
        if any("비판" in t for t in titles):
            errors.append("critique should be woven in, not a separate chapter")
        bounds = [c["start_line"] for c in chapters] + [len(lines)]
        sizes = [sum(map(len, tts[a:b])) for a, b in zip(bounds, bounds[1:])]
        print(f"critique {len(crit)} lines in {len(crit_ch)} chapters, 여러분 {you}x, chars per chapter: "
              + ", ".join(f"{t} {n}" for t, n in zip(titles, sizes)))
    elif not any(c["title"] == "비판과 토론" for c in chapters):
        errors.append("missing chapter '비판과 토론'")
    starts = [c["start_line"] for c in chapters] + [len(lines)]
    if starts[0] != 0 or any(a >= b for a, b in zip(starts, starts[1:])):
        errors.append(f"chapter start_line must start at 0, ascend, and leave every chapter non-empty: {starts[:-1]}")
    for i, l in enumerate(lines):
        if l["speaker"] not in NAMES:
            errors.append(f"line {i}: bad speaker {l['speaker']}")
        if l.get("style") not in STYLES:
            errors.append(f"line {i}: bad style {l.get('style')}")
        if bad := set(BAD_TTS.findall(l["tts_text"])):
            errors.append(f"line {i}: tts_text has {''.join(sorted(bad))!r}")
        if i and l["speaker"] == lines[i - 1]["speaker"]:
            errors.append(f"line {i}: same speaker twice in a row")
    print(f"lines {len(lines)}, tts chars {total} (~{total / 420:.1f} min at measured 420/min), "
          f"longest {len(longest)}, over120 {sum(len(t) > 120 for t in tts)}, "
          f"A share {a_chars / total:.0%}, chapters {[c['title'] for c in chapters]}")
    return errors


def to_md(s):
    starts = {c["start_line"]: c["title"] for c in s["chapters"]}
    out = [f"# {s['title']}", ""]
    for i, l in enumerate(s["lines"]):
        if i in starts:
            out += [f"## {starts[i]}", ""]
        out += [f"**{NAMES[l['speaker']]}**: {l['text']}", ""]
    return "\n".join(out)


if __name__ == "__main__":
    s = json.load(open(sys.argv[1]))
    errors = check(s, "--deepdive" in sys.argv)
    if "--md" in sys.argv:
        open(sys.argv[sys.argv.index("--md") + 1], "w").write(to_md(s))
    for e in errors:
        print("FAIL:", e)
    sys.exit(1 if errors else 0)
