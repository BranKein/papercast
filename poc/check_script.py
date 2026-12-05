"""Check a script.json against the prompt rules; optionally write a readable script.md.

Usage: python check_script.py out/script.json [--md out/script.md]
Exit 1 if a hard rule fails.
"""
import json
import re
import sys

NAMES = {"A": "지윤", "B": "도현"}
STYLES = {"calm", "curious", "excited", "surprised", "skeptical", "amused", "thoughtful", "warm"}
BAD_TTS = re.compile(r"[^가-힣\s.,?!…~]")


def check(s):
    lines, chapters = s["lines"], s["chapters"]
    tts = [l["tts_text"] for l in lines]
    total = sum(map(len, tts))
    a_chars = sum(len(l["tts_text"]) for l in lines if l["speaker"] == "A")
    longest = max(tts, key=len)
    errors = []
    if not 5000 <= total <= 7700:
        errors.append(f"total {total} chars, want 5500-7000 (~15-20 min)")
    if len(longest) > 180:
        errors.append(f"line over 180 chars: {longest[:40]}…")
    if a_chars / total < 0.30:
        errors.append(f"A (지윤) only {a_chars / total:.0%} of chars, want >= 30%")
    if not any(c["title"] == "비판과 토론" for c in chapters):
        errors.append("missing chapter '비판과 토론'")
    if [c["start_line"] for c in chapters] != sorted(c["start_line"] for c in chapters):
        errors.append("chapter start_line not ascending")
    for i, l in enumerate(lines):
        if l["speaker"] not in NAMES:
            errors.append(f"line {i}: bad speaker {l['speaker']}")
        if l.get("style") not in STYLES:
            errors.append(f"line {i}: bad style {l.get('style')}")
        if bad := set(BAD_TTS.findall(l["tts_text"])):
            errors.append(f"line {i}: tts_text has {''.join(sorted(bad))!r}")
        if i and l["speaker"] == lines[i - 1]["speaker"]:
            errors.append(f"line {i}: same speaker twice in a row")
    print(f"lines {len(lines)}, tts chars {total} (~{total / 350:.1f} min), "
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
    errors = check(s)
    if "--md" in sys.argv:
        open(sys.argv[sys.argv.index("--md") + 1], "w").write(to_md(s))
    for e in errors:
        print("FAIL:", e)
    sys.exit(1 if errors else 0)
