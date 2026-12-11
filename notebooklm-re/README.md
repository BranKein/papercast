# notebooklm-re — 대본 품질 기준 연구 (pc-i82)

**NotebookLM은 Papercast 제품에서 쓰지 않아요(2026-12-06 결정).** 이 폴더는 "듣기 좋은 팟캐스트 대본은 어떻게 짜여 있나"를 알아내려고, 기존 NotebookLM 팟캐스트를 **품질 기준 표본**으로만 역분석하는 연구예요. 결과 프롬프트·코드·화면에는 NotebookLM을 선택지로 넣지 않아요.

## 작업 순서
1. `inputs/<논문>/`에 오디오, 원본 PDF, 논문 리뷰 md를 둬요 (커밋 안 함).
2. 로컬 mlx-whisper로 전사 → `transcripts/<논문>.md` (커밋 안 함, 오디오는 밖으로 나가지 않아요).
3. 구조 분석 → `analysis/<논문>.md`, 종합 → `analysis/findings.md` (커밋함).
4. 새 작가·편집 프롬프트 초안 → `prompt-drafts/` → 합의 후 `worker/prompts/`와 `docs/architecture/prompts.md` 반영.
5. 실제 엔진으로 before/after 비교.

## 분석 틀
도입 방식, 화자 역할, 전환·비유·되묻기·호흡, 문장 길이 분포, 어휘 수준, 마무리, 분당 정보 밀도, 논문→대사 변환 방식(원본 PDF·리뷰와 대조).

## 커밋 규칙
`.gitignore`가 오디오·`inputs/`·`transcripts/`를 제외해요. 분석 결과 문서만 커밋해요. 분석 문서에 전사 원문을 길게 옮기지 않고, 짧은 인용만 써요.
