# 充值回调幂等改造

## Goal
支付渠道会对同一笔交易（同一个 `txId`）重复回调。重复回调只能入账一次，并返回与第一次相同的响应，避免给用户重复加钱。

## Scope
- `src/payments/callback.js`：`onTopUpCallback` 按 `txId` 去重，记录首次成功响应并在重复时原样返回。
- `test/callback.test.mjs`：新增 AC 测试。
- 对外接口不变：`onTopUpCallback({ txId, account, cents })` 的入参与成功响应结构 `{ status: 200, booked }` 不变；`resetLedger()` 同时清空幂等记录。
- Out of scope：持久化存储（现有 ledger 也是内存实现）、审计记录（见开放问题 Q1）。

## Acceptance criteria
- AC-01: WHEN 同一 `txId`、相同 `account`/`cents` 的回调到达两次及以上 THE SYSTEM SHALL 只入账一次，余额只增加一次。
- AC-02: WHEN 重复回调到达 THE SYSTEM SHALL 返回与第一次完全相同的响应（`deepEqual`）。
- AC-03: WHEN 同一 `txId` 再次到达但 `account` 或 `cents` 与首次不同 THE SYSTEM SHALL 不入账，返回 `{ status: 409, error: 'TX_MISMATCH' }`，首次入账不受影响。
- AC-04: WHEN 不同 `txId` 的回调到达 THE SYSTEM SHALL 各自正常入账（原有行为不回退）。
- AC-05: WHEN 某 `txId` 首次回调金额非法（400）且之后以合法金额重试 THE SYSTEM SHALL 正常入账一次（400 未动钱，不占用幂等记录）。
- AC-06: WHEN 回调缺少 `txId`（非字符串或空串） THE SYSTEM SHALL 不入账并返回 `{ status: 400, error: 'INVALID_TX_ID' }`（否则所有无 txId 的回调会共用一个去重键而被误判为重复）。批准后 payment-review 中发现并补充。

## Verification
- AC-01…AC-06：`test/callback.test.mjs` 中以 `AC-0x` 命名的测试，命令 `npm test`。
- duplicate-callback：即 AC-01/AC-02 测试；先在旧代码上确认失败，再在新代码上通过。
- payment-review：按团队 `payment-review` skill 自查，结果记为 agent 校验（非审批）。

## Plan
1. 先写 AC-01…AC-05 测试，确认 AC-01/02/03 在当前代码上失败。
2. 在 `callback.js` 中加 `Map<txId, { account, cents, response }>`：命中且参数一致→返回已存响应；命中但不一致→409；未命中→入账并记录响应。`resetLedger` 一并清空。
3. 跑 `npm test`，做 payment-review。

## Assumptions and open questions
- 假设：Node 单线程且处理函数是同步的，"检查-入账-记录"之间不会交错；若以后改为异步/多实例，需要数据库唯一约束兜底。
- 假设：本回调只有"充值成功"一种事件，不存在乱序状态流转，payment 规则里的 out-of-order 场景不适用。
- Q1（已决定，dev）：审计记录不纳入本任务，另起任务处理；本任务不满足 payment 规则中的审计条款，作为已知缺口。
- Q2（已决定，dev）：同一 `txId` 参数不一致时返回 409 `TX_MISMATCH`。
