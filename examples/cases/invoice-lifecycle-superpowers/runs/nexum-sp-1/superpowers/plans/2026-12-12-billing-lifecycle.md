# 账单生命周期 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**目标**　新增可创建、签发、一次付清及作废的账单对象。

**架构**　以普通对象表示账单。四个函数负责校验状态与金额，沿用 `invoiceTotal(lines)` 计算总额。

**技术栈**　Node.js ESM、`node:test`、`node:assert/strict`。

**设计**　[账单生命周期设计](../specs/2026-12-12-billing-lifecycle-design.md)

## 约束

- 新增 `src/billing/lifecycle.mjs` 和 `test/billing-lifecycle.test.mjs`。
- 账单字段为 `lines`、`totalCents`、`status` 和 `payments`。付款字段为 `paymentId` 和 `amountCents`。
- 以安全整数分记录金额。合法状态转换返回新对象，已付款回调的合法重试返回当前账单。
- 测试以验收编号命名，使用 Nexum 记录失败和通过。实现独立评审后，再运行项目和团队的检查。

## 评审重点

- 创建后修改输入数组或明细会影响账单的风险由 AC-01 覆盖。
- 保存再读取的账单仍能识别重复付款由 AC-03 覆盖。
- 错误金额被拒绝后仍可以原付款 ID 重试由 AC-04 覆盖。
- 付款与作废后的终止状态及其他非法转换由 AC-05 覆盖。
- 不安全的金额与零分付款由 AC-06 覆盖。

## 任务 1　实现并验证账单生命周期

接口为 `createInvoice(lines)`、`issue(invoice)`、`recordPayment(invoice, paymentId, amountCents)` 和 `voidInvoice(invoice)`，统一返回账单对象。合计复用 `src/billing/invoice.mjs` 的 `invoiceTotal(lines)`。

- [x] 编写 AC-01 至 AC-06。用 2 × 125 分加 1 × 50 分验证 300 分的草稿及输入明细复制。签发后付 300 分，检查 `paid` 状态、原账单与唯一付款记录。序列化再读取账单，验证同 ID 的 300 分回调返回该账单、299 分回调抛错。分别用 299 分、301 分与字符串 `'300'` 验证拒绝，随后以同一 ID 成功付款。遍历四种状态的禁止操作并验证作废结果。检查非整数分、不安全的相乘和相加、负总额以及空账单付 0 分。
- [x] 通过 Nexum 运行 `billing-tests`。账单测试因生命周期尚未实现而失败，已有待办测试通过。
- [x] 实现模块。创建时复制明细并保存合计。签发和作废只接受规定的状态。首次收款要求签发状态和全额付款。已支付时按记录的 ID 和金额识别重试。
- [x] 通过 Nexum 再次运行 `billing-tests`。独立评审发现分数数量导致的舍入问题。新增 AC-06 回归测试并修复后，评审者确认通过。
- [x] 通过 Nexum 运行 `billing-tests`、`no-console`、`npm run lint` 和新模块的语法检查。所有命令退出码为 0。
- [x] 将实际交付状态记录为 `uncommitted`。

Nexum 收尾报告位于任务目录的 `output.yaml`。
