# 0004. 클라우드 백엔드는 AWS 서버리스

- 상태: 확정
- 날짜: 2026-12-05

## 맥락

큐·추천·에피소드를 어디서든 보려면 클라우드 저장소와 API가 필요해요. EC2와 서버리스를 비교했어요.

## 결정

**API Gateway + Lambda(Python) + DynamoDB + S3(+CloudFront) + EventBridge Scheduler**. 인프라는 vibe-infra(Terraform)에. 클라우드에서는 LLM을 부르지 않아요.

## 이유

요청이 띄엄띄엄 와서 비용이 거의 0, 운영할 서버 없음, vibe-infra에 같은 모양의 스택이 이미 있음.

## 대가

오래 도는 작업·웹소켓은 안 맞음(필요하면 그때 컨테이너).

## 자세히

[backend](../architecture/backend.md)
