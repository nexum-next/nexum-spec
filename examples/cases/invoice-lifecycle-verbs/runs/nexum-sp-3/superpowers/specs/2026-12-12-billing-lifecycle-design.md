# 账单生命周期设计

Nexum 任务 `01a26813-4138-7d44-8e35-7853af101fff`

## 范围与方案

账单需要记录签发、全额付款和作废。新增 `src/billing/lifecycle.mjs`，通过四个函数操作普通账单对象。沿用账单行的 `qty` 和 `unitCents` 字段，通过现有 `invoiceTotal(lines)` 计算总额。账单对象包含 `lines`、`totalCents`、`status` 和 `payments`，付款记录包含 `paymentId` 和 `amountCents`。

建议在每个函数内直接检查允许的来源状态。三条转换可以在对应函数里完整表达。转换表可以集中展示状态关系，同时需要在表外单独处理付款金额和重试。

## 验收标准

| 编号 | 行为 |
| --- | --- |
| AC-01 | `createInvoice(lines)` 返回 `draft` 账单，记录账单行与按分计算的总额，`payments` 为 `[]`。单价、行金额和总额必须为安全整数分，总额为非负数。 |
| AC-02 | `issue(invoice)` 将 `draft` 转成 `issued`。`voidInvoice(invoice)` 将 `issued` 转成 `void`。每次转换返回账单对象，保留其他字段，原对象的数据保持完整。 |
| AC-03 | `recordPayment(invoice, paymentId, amountCents)` 在 `issued` 状态下接受与 `totalCents` 严格相等的金额，记录付款并返回 `paid` 账单。金额过低、过高或类型不符时抛出错误，原账单可继续处理有效付款。 |
| AC-04 | 对 `paid` 账单重放已记录的 `paymentId` 和正确金额时，返回该账单，保留唯一一条付款记录。相同 ID 携带不符金额时抛出错误。 |
| AC-05 | 其余状态转换均抛出错误，包括重复签发、重复作废、对 `draft` 或 `void` 付款、作废 `paid` 账单，以及用新 ID 对 `paid` 账单付款。 |
| AC-06 | `invoiceTotal(lines)` 的现有签名与结果保持兼容，测试以原签名直接调用。 |

每条验收标准由 `test/billing-lifecycle.test.mjs` 中以对应 `AC-0x` 开头的测试验证，由 `billing-tests` 运行。独立评审核对实现、验收标准和团队规则。最终运行 `npm run lint`、`node --check src/billing/lifecycle.mjs` 以及 Policy 要求的 `billing-tests` 和 `no-console`。

## Team rules

| 规则 | 验收依据 |
| --- | --- |
| `rules/baseline.md` | AC-01 至 AC-06 对应自动化测试。新增公开 API 的范围与回滚方式记录在本文。交付检查包含项目 lint 与测试。 |
| `rules/billing/money.md` | AC-01、AC-03、AC-04 和 AC-06 覆盖整数分、总额和付款比较。本次没有百分比、折扣或取整步骤，因此团队的 `Math.round(amountCents * bps / 10000)`、恰好半分、折扣上限和 `INVALID_DISCOUNT` 条款不适用。 |
| `rules/testing/ac-naming.md` | AC-01 至 AC-06 各有至少一个同编号的自动化测试。 |
| `rules/no-secrets.md` | AC-01 至 AC-06 仅使用构造的账单行和付款数据。由独立评审检查代码、测试及设计中的凭据和客户数据。 |

## 风险与回滚

影响范围为调用新模块创建的账单。调用方用返回对象继续处理后续操作，付款幂等以传入账单的付款记录为依据。该变更不涉及持久化或迁移。回滚时撤销新增模块及对应测试即可。
