#!/bin/bash
# Codex writes the script (writer pass → editor pass), then automatic checks.
# Usage: ./gen_script.sh   (reads inputs/paper.pdf + inputs/review.md, writes out/)
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p out
[ -f inputs/paper.txt ] || pdftotext -layout inputs/paper.pdf inputs/paper.txt

run_codex() {  # $1 = output file; prompt on stdin
  codex exec --skip-git-repo-check --ephemeral -s read-only \
    -c model_reasoning_effort='"high"' -o "$1" - > "out/$(basename "$1" .json).log" 2>&1
}

t0=$(date +%s)
{ cat prompts/script-writer.md
  echo; echo "## 논문 본문"; cat inputs/paper.txt
  echo; echo "## 리뷰"; cat inputs/review.md
  echo; echo "위 지침대로 대본 JSON 하나만 출력하세요. 파일을 만들거나 명령을 실행하지 마세요."
} | run_codex out/script.draft.json
t1=$(date +%s); echo "writer pass: $((t1-t0))s"
uv run python check_script.py out/script.draft.json || true

{ cat prompts/script-editor.md
  echo; echo "## 작가 지침"; cat prompts/script-writer.md
  echo; echo "## 원고 JSON"; cat out/script.draft.json
  echo; echo "## 원고 자동 검사 결과"; uv run python check_script.py out/script.draft.json 2>&1 || true
  echo; echo "## 논문 본문"; cat inputs/paper.txt
  echo; echo "## 리뷰"; cat inputs/review.md
  echo; echo "위 지침대로 고친 전체 대본 JSON 하나만 출력하세요. 파일을 만들거나 명령을 실행하지 마세요."
} | run_codex out/script.json
t2=$(date +%s); echo "editor pass: $((t2-t1))s"
uv run python check_script.py out/script.json --md out/script.md
