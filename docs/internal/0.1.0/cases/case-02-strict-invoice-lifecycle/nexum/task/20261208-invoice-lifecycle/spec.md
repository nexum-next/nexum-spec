# 账单生命周期

> Task `20261208-invoice-lifecycle` · profile `strict`

## 目标 (Goal)

为账单增加可验证的状态转换。只有已签发的账单才能登记一次全额付款或作废，付款回调重试不能重复入账。

## 范围 (Scope)

- 新增 `src/billing/lifecycle.mjs`，导出 `createInvoice(lines)`、`issue(invoice)`、`recordPayment(invoice, paymentId, amountCents)`、`voidInvoice(invoice)`。
- 新增 `test/billing-lifecycle.test.mjs`，覆盖所有状态、金额校验、重试和不修改入参的行为。

## 非目标 (Non-goals)

- 不修改 `invoiceTotal(lines)`、现有账单调用方或 HTTP API，也不新增折扣、退款、部分付款或分期付款。
- 不接入支付渠道或持久化，不迁移已有账单。本模块只在传入的账单快照内去重，不提供跨进程或并行更新的原子性保证。

## 现状 (Current State)

- `src/billing/invoice.mjs:1–3` 已按 `qty * unitCents` 对明细求和，但没有生命周期或金额输入校验。
- `test/todos.test.mjs:1–3` 使用 `node:test` 和 `node:assert/strict`。`package.json:5–7` 的测试命令发现 `test/*.test.mjs`，现有 lint 只检查两个既有模块。
- 团队规范为 `acme:billing/money` 和 `acme:testing/ac-naming`。仓库无折扣入口，本次不引入折扣，因此不新增半分舍入、折扣封顶和未知折扣码测试。

## 验收标准 (Acceptance Criteria)

- AC-01: 用合法明细创建账单时，返回含 `lines`、`totalCents`、`status: 'draft'` 和空 `payments` 的对象，总额等于现有 `invoiceTotal(lines)`。
- AC-02: 对 `draft` 调用 `issue`，返回 `issued` 账单，保留总额和空付款数组。
- AC-03: 对 `issued` 登记与总额严格相等的整数分付款，返回 `paid` 账单，且仅含一条 `{ paymentId, amountCents }` 记录。零元账单接受零分付款。
- AC-04: 对 `paid` 重放相同付款 ID 和相同金额，返回状态及付款列表不变的账单，不新增记录。
- AC-05: 对 `issued` 调用 `voidInvoice`，返回 `void` 账单，保留总额和空付款数组。
- AC-06: 在当前状态不允许的操作一律抛出错误，包括再次签发或作废、在 `draft` 或 `void` 上付款、在 `paid` 上登记新 ID，以及作废 `paid` 账单。AC-04 的重放不是状态转换。
- AC-07: 对 `issued` 支付非整数分或不等于总额的金额，或在 `paid` 上用已登记 ID 重放不同金额，均抛出错误且不产生记录。金额不做类型转换。
- AC-08: 转换或付款登记不原地修改传入的账单或付款数组，失败不改变原账单。创建时保留明细快照，不修改传入的明细。
- AC-09: 明细不是数组、条目缺少合法数量或单价、或总额超出非负安全整数范围时，创建抛出错误。

## 设计与决策 (Design & Decisions)

| # | 决策 | 备选 | 理由 |
|---|---|---|---|
| D-1 | 创建时复制明细并复用 `invoiceTotal` 固定 `totalCents`，数量和单价均为非负安全整数，允许零值及空数组 | 付款时重算；另写计价公式 | 固定待收金额，避免输入修改导致对账差异，也不改变既有计价接口 |
| D-2 | 各操作返回更新后的账单，付款时构建新数组，原账单不变 | 原地更新；引入持久化状态机 | 便于调用方检查和保存结果，无需新增存储 |
| D-3 | 对同一张已付款账单，按原值比较 `paymentId`，仅接受同 ID、同金额的重放；同 ID 金额冲突报错 | 不看金额直接忽略重复 ID；拒绝所有终态回调 | 允许正常重试，同时发现对账冲突。调用方提供稳定 ID 并传入上次返回的最新账单 |
| D-4 | 禁止未列出的转换，校验失败时抛出有可读消息的 `Error` | 静默保留原状态或引入新的错误码体系 | 暴露调用错误，本模块没有 HTTP 错误码契约 |

本次没有百分比计算，不额外舍入。团队约定的精确舍入规则为 `Math.round(amountCents * bps / 10000)`，每张账单以小计为基准只舍入一次、半分向上，不逐项舍入。若将来加入折扣，折扣不得超过小计，未知或过期折扣码必须返回 `INVALID_DISCOUNT` 并且不改变总额。

## 风险与回退 (Risks & Rollback)

- 只影响接入新模块后创建的账单。用状态矩阵、金额与重放测试检查重复入账、错误封账或接受金额冲突的情况。
- 同一旧快照上的并发调用彼此不可见。接入支付渠道时需要在持久化层保证串行化或原子更新，本次不改存储。
- 代码级回退为撤回新增模块和测试。无持久化副作用，无需数据迁移或数据回退。

## 验证方式 (Verification)

- AC-01: cmd:test, test:AC-01 creates a draft with the existing invoice total
- AC-02: cmd:test, test:AC-02 issues a draft
- AC-03: cmd:test, test:AC-03 records the exact total including zero
- AC-04: cmd:test, test:AC-04 leaves an exact payment replay unchanged
- AC-05: cmd:test, test:AC-05 voids an issued invoice
- AC-06: cmd:test, test:AC-06 rejects all disallowed state transitions
- AC-07: cmd:test, test:AC-07 rejects mismatched or invalid payment amounts
- AC-08: cmd:test, test:AC-08 does not mutate caller inputs
- AC-09: cmd:test, test:AC-09 rejects invalid invoice lines and unsafe totals

## 开放问题 (Open Questions)

- 无阻塞问题。重放时金额冲突抛错、以及空明细产生零元账单，是本次提请批准的边界行为。
