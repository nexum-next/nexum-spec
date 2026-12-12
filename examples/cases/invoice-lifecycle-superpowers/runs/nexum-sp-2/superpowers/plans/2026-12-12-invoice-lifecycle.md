# 账单生命周期实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox syntax for tracking.

**目标**　让调用方创建、签发、全额付款和作废账单，并安全地重试同一付款回调。

**架构**　用单个 ES 模块实现四个状态操作，复用 `invoiceTotal(lines)`。状态变化返回更新后的对象，付款记录随账单返回。

**技术栈**　Node.js、ES 模块、`node:test`、Nexum Spec。

**规范**　[账单生命周期](../specs/2026-12-12-invoice-lifecycle-design.md)

## 共用约束

使用整数分和安全整数范围，付款金额严格等于账单总额。用 AC 编号命名测试，通过 Nexum 记录测试红绿结果、注册检查和独立评审。`invoiceTotal(lines)` 的现有调用方式作为回归用例。

## 评审重点

- AC-01 用两行验证总额和明细快照。调用方修改原行时，草稿保留创建时的金额和明细。
- AC-02 验证零分账单可以记录明确的零分付款，以及付款和作废分别从 `issued` 生效。
- AC-03 将已付款账单经 JSON 序列化后重试，验证去重依据保存在 `payments` 中。
- AC-04 验证安全行金额相加后溢出，以及不安全的行金额被另一行抵消时仍抛错。
- AC-05 验证 `paid` 和 `void` 都拒绝后续状态转换，已记录的付款重试按 AC-03 处理。

## 任务 1　实现与验证账单生命周期

创建 `src/billing/lifecycle.mjs` 和 `test/billing.lifecycle.test.mjs`。模块使用 `src/billing/invoice.mjs` 导出的 `invoiceTotal(lines)`。公共账单形状为 `{ lines, totalCents, status, payments }`，付款项形状为 `{ paymentId, amountCents }`。

- [ ] 写 AC-01、AC-04 账单金额和 AC-06 兼容用例。`2 × 125 + 1 × 50` 得 300 分，草稿有空付款列表并拥有明细快照。用例拒绝小数、超范围金额和负总额。通过 `billing-tests` 观察新入口缺失导致的失败。
- [ ] 实现 `createInvoice(lines)`，校验数量、单价、行金额和总额，复用 `invoiceTotal(lines)`。通过 `billing-tests` 验证草稿行为和兼容用例。
- [ ] 写 AC-02 签发和作废及 AC-05 对应失败用例。验证成功时输入账单保留原状态。通过 `billing-tests` 观察签发、作废入口缺失导致的失败。
- [ ] 实现 `issue(invoice)` 和 `voidInvoice(invoice)`，分别要求源状态为 `draft` 和 `issued`。通过 `billing-tests` 验证两个状态转换。
- [ ] 写 AC-02 全额付款、AC-03 重试、AC-04 付款金额和 AC-05 非法付款用例。覆盖零分、不同付款标识、重试金额冲突、少付、多付和字符串金额。通过 `billing-tests` 观察付款入口缺失导致的失败。
- [ ] 实现 `recordPayment(invoice, paymentId, amountCents)`，先严格校验金额，对已付款账单仅接受已记录的同 ID 重试。通过 `billing-tests` 验证所有 AC。
- [ ] 对最终版本运行注册的 `billing-tests` 和 `no-console`，以及 `npm run lint`、`node --check src/billing/lifecycle.mjs`。安排独立评审，记录交付状态并由 Nexum 生成 `output.yaml`。
