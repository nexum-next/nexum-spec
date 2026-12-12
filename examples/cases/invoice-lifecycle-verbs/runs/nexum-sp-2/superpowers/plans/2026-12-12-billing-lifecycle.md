# 账单生命周期实施计划

> **For agentic workers:** Use `superpowers:executing-plans` or `superpowers:subagent-driven-development`. Track progress with the checkboxes below.

**目标**：新增创建、开具、全额收款与作废四个操作。

**实现**：`src/billing/lifecycle.mjs` 使用 `invoiceTotal(lines)` 计算账单总额，转换时返回更新快照。`test/billing-lifecycle.test.mjs` 通过公开函数覆盖 AC-01 至 AC-05。

**环境**：Node.js ES modules、`node:test`、`node:assert/strict`。

**规格**：[账单生命周期设计](../specs/2026-12-12-billing-lifecycle-design.md)

## 约束

- 单价、明细金额和账单总额使用非负安全整数分。
- 测试名以对应的 AC 编号开头。先记录失败测试，再写实现。
- 交付前通过项目测试和 lint、Nexum 的 `billing-tests` 和 `no-console`，并取得独立评审。

## 评审重点

- 验证超过安全整数范围的总额、非整数明细和单价，以及 `0` 分账单。
- 验证同一 ID 的重复回调与金额冲突，并覆盖不同 ID 对已付款账单的回调。
- 验证付款失败后仍可重试，转换及失败操作都保留输入快照。

## 实施步骤

- [x] 新建 `test/billing-lifecycle.test.mjs`，导入四个公开函数。AC-01 用 `[{ qty: 2, unitCents: 125 }, { qty: 1, unitCents: 75 }]` 验证总额为 `325`、等于 `invoiceTotal(lines)`、初始状态为 `draft` 且付款为空。验证明细为独立浅拷贝，拒绝非整数单价、非整数明细金额、负值和安全整数溢出。
- [x] 编写 AC-02 至 AC-05。验证开具和作废的快照，记录 `325` 分付款后得到 `{ paymentId: 'payment-1', amountCents: 325 }` 和 `paid` 状态，`324`、`326`、`325.5` 及 `'325'` 均抛错。验证 `0` 分账单用 `0` 结清。验证同 ID 同金额返回当前账单，同 ID 金额不符抛错。检查三种操作对各非法来源状态均抛错，付款失败后仍可用同一 ID 以正确金额重试。
- [x] 运行 `nexum task verify --expect fail --id billing-tests`。确认新测试因找不到 `lifecycle.mjs` 失败，既有测试仍通过。
- [x] 新建 `src/billing/lifecycle.mjs`。实现 `createInvoice(lines)`，复制明细、验证单价和明细金额、用 `invoiceTotal` 求总额并验证上限。实现 `issue(invoice)` 与 `voidInvoice(invoice)`，分别守卫 `draft` 和 `issued`。实现 `recordPayment(invoice, paymentId, amountCents)`，允许 `issued` 收款和 `paid` 重放已登记 ID，校验全额后只在首次成功时追加付款。
- [x] 运行 `npm test`、`npm run lint`、`node --check src/billing/lifecycle.mjs` 与 `git diff --check`。确认生命周期测试和既有测试通过，检查命令成功退出。
- [x] 修正独立评审发现的金额精度问题。先用 AC-01 回归测试复现接近安全整数上限的半分被乘法舍掉的情况，再验证分数数量是否精确产生整数分。回归测试由失败转为通过，完整测试通过 11 项。

独立评审结论及 `nexum task done` 的最终检查结果由 Nexum 任务记录保存。
