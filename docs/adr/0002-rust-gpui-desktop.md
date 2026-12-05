# 0002. PC 화면은 Rust + GPUI 데스크톱 앱

- 상태: 확정
- 날짜: 2026-12-05

## 맥락

PC에서 추천 카드를 보고 오른쪽 큐 사이드바로 끌어 놓고, PDF를 끌어 올리는 화면이 필요해요. 처음엔 웹(React)으로 기획했어요.

## 결정

**Rust + GPUI**(Zed의 GUI 프레임워크) 데스크톱 앱으로 만들어요. 웹은 낮은 우선순위로 내려요.

## 이유

사용자 선택. 네이티브 속도, Finder 파일 끌어 놓기(`ExternalPaths`)와 앱 안 끌기를 GPUI가 지원.

## 대가

GPUI는 1.0 전이고 crates.io 배포가 멈춰 있어 git 커밋 고정이 필요, 문서가 적어 AI가 코드를 잘 못 씀. 첫 스파이크에서 막히면 Tauri 2 또는 egui로 바꿈.

## 자세히

[desktop-app](../architecture/desktop-app.md)
