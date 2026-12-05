#!/bin/bash
# Codex writes the script (writer pass → editor pass), then automatic checks.
# Usage: ./gen_script.sh            (original format → out/script.json)
#        ./gen_script.sh deepdive   (Deep Dive format → out/script-deepdive.json)
# Deep Dive: after the writer and after the editor, if the script is under the minimum length,
# an expander pass adds depth (max 2 expander passes in total).
# Reads inputs/paper.pdf + inputs/review.md.
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p out
[ -f inputs/paper.txt ] || pdftotext -layout inputs/paper.pdf inputs/paper.txt
v=${1:+-$1}  # "" or "-deepdive"
writer=prompts/script-writer$v.md editor=prompts/script-editor$v.md expander=prompts/script-expander$v.md
draft=out/script$v.draft.json final=out/script$v.json
check() { uv run python check_script.py "$@" ${v:+--deepdive}; }
expands=0 max_expands=2

run_codex() {  # $1 = output file; prompt on stdin
  codex exec --skip-git-repo-check --ephemeral -s read-only \
    -c model_reasoning_effort='"high"' -o "$1" - > "out/$(basename "$1" .json).log" 2>&1
}

pass() {  # $1 = prompt file, $2 = input script, $3 = output, $4 = check heading; Codex rewrites the script
  local t=$(date +%s) src=out/pass-input.json
  cp "$2" $src  # $2 may be $3 itself
  { cat $1
    echo; echo "## 작가 지침"; cat $writer
    echo; echo "## 현재 대본 JSON"; cat $src
    echo; echo "## $4"; check $src 2>&1 || true
    echo; echo "## 논문 본문"; cat inputs/paper.txt
    echo; echo "## 리뷰"; cat inputs/review.md
    echo; echo "위 지침대로 전체 대본 JSON 하나만 출력하세요. 파일을 만들거나 명령을 실행하지 마세요."
  } | run_codex $3
  echo "$(basename $1 .md): $(($(date +%s)-t))s"
}

fill() {  # $1 = script; expander passes while it is too short and the budget lasts
  while [ -f $expander ] && [ $expands -lt $max_expands ] && { check $1 || true; } | grep -q " short)"; do
    expands=$((expands+1))
    pass $expander $1 $1 "분량 검사 결과 (모자란 글자 수와 장별 글자 수)"
    check $1 || true
  done
}

t0=$(date +%s)
{ cat $writer
  echo; echo "## 논문 본문"; cat inputs/paper.txt
  echo; echo "## 리뷰"; cat inputs/review.md
  echo; echo "위 지침대로 대본 JSON 하나만 출력하세요. 파일을 만들거나 명령을 실행하지 마세요."
} | run_codex $draft
echo "writer pass: $(($(date +%s)-t0))s"
check $draft || true
fill $draft

pass $editor $draft $final "원고 자동 검사 결과 (FAIL은 모두 고쳐야 해요)"
fill $final
echo "expander passes: $expands/$max_expands, total: $(($(date +%s)-t0))s"
check $final --md ${final%.json}.md
