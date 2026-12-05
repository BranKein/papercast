# 0001. Mac 일꾼과 파이프라인은 Python

- 상태: 확정
- 날짜: 2026-12-05

## 맥락

Mac에서 PDF 받기·리뷰·대본·오디오를 돌리는 일꾼 언어를 정해야 해요.

## 결정

**Python 3.12 + uv**로 써요. POC(`poc/`)도 Python이에요. 백엔드 Lambda도 Python으로 맞춰요.

## 이유

`notebooklm-py`, TTS(mlx-audio 등), PDF 도구가 모두 Python이라 감싸는 코드가 거의 없음. POC 코드를 그대로 키울 수 있음.

## 대가

데스크톱 앱(Rust)과 언어가 달라 모델 코드를 공유 못 함 → API 스키마(OpenAPI)로 맞춤.

## 자세히

[worker-pipeline](../architecture/worker-pipeline.md)
