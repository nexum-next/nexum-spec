# Invoice Lifecycle Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal** 实现账单的创建、签发、付款和作废。

**Architecture** 在独立模块中实现对象状态转换。创建时复用现有总额计算，付款时从账单上的记录识别重试。

**Tech Stack** Node.js ES modules, `node:test`, `node:assert/strict`

**Spec** [账单生命周期设计](../specs/2026-12-12-invoice-lifecycle-design.md)

## Global Constraints

- 数量、单价分值和总额为非负安全整数，允许零分。
- 付款 ID 支持非空字符串和安全整数。
- 状态转换返回新的账单对象，调用方把返回值用于下一次操作。
- 测试名称含验收编号。运行项目测试、lint 和 no-console 检查，再由独立审阅者检查整个变更。

## Review Focus

- 两个明细共 750 分，拷贝后修改原明细不影响账单（AC-01）。
- 总额超过安全整数范围时拒绝，0 分账单可以记一笔 0 分付款（AC-01、AC-03）。
- 已付款账单经 JSON 往返后仍可重试，重试过程中金额冲突抛错（AC-05、AC-06）。
- 作废后，即使金额正确也不能付款（AC-07）。
- 已付款账单拒绝另一个付款 ID（AC-07）。

### Task 1 — 生命周期模块

新增 `src/billing/lifecycle.mjs` 和 `test/billing-lifecycle.test.mjs`。模块消费 `invoiceTotal(lines)`，导出 `createInvoice(lines)`、`issue(invoice)`、`recordPayment(invoice, paymentId, amountCents)`、`voidInvoice(invoice)`。

- [ ] 写 AC-01 至 AC-07 自动测试。用 2 × 250 和 1 × 250 的明细断言总额 750，检查四种状态、付款条目及输入对象未被更改。覆盖上列边界，并用 749、751、字符串 `'750'`、750.5 和 `NaN` 断言金额错误。用所有不允许的状态与操作组合断言转换错误。
- [ ] 运行 `node --test test/billing-lifecycle.test.mjs`。预期模块缺失。建仅含空导出函数的临时脚手架再运行，预期每个验收标准因行为缺失失败。
- [ ] 实现四个函数。先验证明细并使用现有计算函数保存安全整数总额。状态转换保持输入对象不变。仅允许已记录的付款 ID 在 `paid` 上重试，金额仍须匹配。
- [ ] 运行 `npm test`、`npm run lint`、`node --check src/billing/lifecycle.mjs` 和 no-console 检查。预期测试全部通过，检查均退出成功。
- [ ] 提交隔离检出中的变更并委托独立审阅者检查全部文件，然后再把经过验证的文件带回用户工作区。

## 验证记录

- AC-01 至 AC-07 对应的 11 项测试先在空实现上按预期失败，实现后 `npm test` 的 12 项测试全部通过。
- 独立审阅发现付款金额在账单总额无效时可能绕过校验，稀疏明细可能被跳过。两项回归测试先复现问题，修复后 `npm test` 的 14 项测试全部通过。
- `npm run lint`、`node --check src/billing/lifecycle.mjs`、`no-console` 和 `git diff --check` 均通过。
