# 账单生命周期实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan. Steps use checkboxes for tracking.

**目标**是实现账单的创建、签发、付款、回调重试和作废。

**架构**采用独立的 ES 模块。`createInvoice` 复用现有求和函数，后续转换读取账单中的状态和总额，返回转换后的对象。

**技术栈**使用 Node.js ES modules、`node:test` 和 `node:assert/strict`。

**设计**见 [账单生命周期设计](../specs/2026-12-12-invoice-lifecycle-design.md)。

## 全局约束

- 只扩展账单生命周期，现有求和函数的签名继续可用。
- 数量、金额和总额使用非负安全整数。付款使用严格相等检查。
- 每个验收条件有测试，测试名称以 AC 编号开头。测试使用合成数据。

### Task 1 — 账单状态转换

创建 `test/billing-lifecycle.test.mjs` 和 `src/billing/lifecycle.mjs`。新模块使用 `invoiceTotal(lines)`，导出 `createInvoice(lines)`、`issue(invoice)`、`recordPayment(invoice, paymentId, amountCents)` 和 `voidInvoice(invoice)`，返回新的账单状态或既有付款结果。

- [x] 写验收测试。AC-01 用 2 件 125 分与 3 件 75 分的明细验证总额 475 分、草稿、空付款数组、明细快照和签发。AC-02 验证 475 分付款成功，拒绝 474、476、475.5 分和字符串 `"475"`，也拒绝负值、非整数及超过安全整数总额的明细。AC-03 重放 `payment-1` 的 475 分回调，验证仍只有一笔，重放 474 分抛错。AC-04 对已签发账单验证作废，并验证其余非法转换。AC-05 冻结输入账单及付款数组，验证签发、付款和作废可以生成后续状态，并直接回归 `invoiceTotal(lines)`。
- [x] 通过 Nexum 执行 `billing-tests`。新增用例应因生命周期模块尚未实现而失败。
- [x] 创建模块。创建草稿时复制明细并核对数量、单价和总额。签发与作废分别验证源状态。`recordPayment` 允许已签发账单全额付款，以及已付款账单重试同一笔全额付款。错误发生时保持输入对象。
- [x] 用相同的 `billing-tests` 检查记录通过结果。通过 Nexum 运行 `no-console`、`npm run lint` 和 `node --check src/billing/lifecycle.mjs`。
- [x] 由独立评审者对照 AC-01 至 AC-05 和设计中的 Team rules 检查最终变更。

评审补充了三项测试，覆盖总额被改写为非法值、重放金额与原记录冲突，以及数值付款 ID 的重复回调。Nexum 记录了三个回归用例先失败、修复后随全量套件通过的结果。交付记录保存在本任务的 `output.yaml`。

## 重点边界

- 明细数组和行对象在创建后由调用者改动，草稿保留原数据与总额（AC-01）。
- 金额为零的账单可以用零分完整结清（AC-02）。
- 两条各自有效的明细加总超过安全整数时拒绝创建（AC-02）。
- 金额数值相同的字符串不会通过付款核对（AC-02）。
- 已付款账单只允许重试已有付款，新的 ID 仍属于非法转换（AC-04）。
