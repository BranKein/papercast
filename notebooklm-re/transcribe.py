"""Transcribe inputs/<slug>/audio.m4a -> transcripts/<slug>.md (local mlx-whisper, nothing leaves the Mac)."""
import sys, pathlib, mlx_whisper
MODEL = "mlx-community/whisper-large-v3-mlx"
root = pathlib.Path(__file__).parent
for d in sorted((root / "inputs").iterdir()):
    out = root / "transcripts" / f"{d.name}.md"
    if out.exists() or not (d / "audio.m4a").exists():
        continue
    r = mlx_whisper.transcribe(str(d / "audio.m4a"), path_or_hf_repo=MODEL, language="ko", condition_on_previous_text=False)
    lines = [f"[{int(s['start'])//60:02d}:{int(s['start'])%60:02d}] {s['text'].strip()}" for s in r["segments"]]
    out.parent.mkdir(exist_ok=True)
    out.write_text("\n".join(lines) + "\n")
    print("done", d.name, len(lines), flush=True)
