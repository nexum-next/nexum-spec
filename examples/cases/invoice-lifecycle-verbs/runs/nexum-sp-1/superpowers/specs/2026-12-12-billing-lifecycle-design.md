# 账单生命周期设计

## 范围

在 `src/billing/lifecycle.mjs` 新增四个导出函数，供调用方创建、签发、收款和作废账单。账单对象包含 `lines`、`totalCents`、`status` 和 `payments`。支付条目包含 `paymentId` 和 `amountCents`。现有 `invoiceTotal(lines)` 保留原有接口和计算行为。此次仅增加内存中的对象操作，涉及的接口变化是新增这四个导出函数。

## 实现方式

使用直接接收并返回账单对象的函数，复用 `invoiceTotal` 计算创建时的总额。状态变化通过返回新对象表达，收款时创建新的 `payments` 数组。调用方将上一步返回的账单传给下一次操作。每个操作只需检查一个来源状态，直接在函数中表达这些规则即可。

## 验收条件

| 编号 | 行为 | 验证 |
| --- | --- | --- |
| AC-01 | `createInvoice(lines)` 创建 `draft` 账单，设置 `totalCents` 和空 `payments`。金额使用整数分，超出安全整数范围或含小数分的账单金额抛错。 | `billing-tests` 中以 `AC-01` 命名的测试 |
| AC-02 | `issue(invoice)` 将 `draft` 转为 `issued`，保留账单明细、总额和付款记录。 | `billing-tests` 中以 `AC-02` 命名的测试 |
| AC-03 | `recordPayment(invoice, paymentId, amountCents)` 仅在金额等于账单总额时将 `issued` 转为 `paid`，并保存一条付款记录。少付、多付和类型不匹配均抛错，原账单可继续处理。 | `billing-tests` 中以 `AC-03` 命名的测试 |
| AC-04 | `paid` 账单收到相同 `paymentId` 和相同金额时返回当前账单，付款记录仍只有一条。同一 ID 携带不同金额时抛错。 | `billing-tests` 中以 `AC-04` 命名的测试 |
| AC-05 | `voidInvoice(invoice)` 将 `issued` 转为 `void`，保留总额和付款记录。 | `billing-tests` 中以 `AC-05` 命名的测试 |
| AC-06 | 其余状态转换均抛错，包括对草稿或作废账单付款、用新 ID 对已付款账单重复付款、重复签发和重复作废。 | `billing-tests` 中以 `AC-06` 命名的测试 |
| AC-07 | 各状态操作保留输入账单及其付款数组。 | `billing-tests` 中以 `AC-07` 命名的测试 |

## Team rules

| 规则 | 适用方式 |
| --- | --- |
| `rules/baseline.md` | AC-01 到 AC-07 都由自动化测试覆盖。范围与回滚说明记录新增公开接口。交付时运行项目检查并记录结果。 |
| `rules/billing/money.md` | AC-01、AC-03 和 AC-04 验证整数分和金额比较。本次复用既有总额函数。团队的百分比舍入规则为对发票小计应用一次 `Math.round(amountCents * bps / 10000)`，本次无百分比或折扣，因此半分钱舍入、折扣封顶和 `INVALID_DISCOUNT` 用例均不适用。 |
| `rules/no-secrets.md` | AC-01 到 AC-07 仅使用合成数据。新增模块无需接触凭据、私有 URL 或客户数据，由独立评审核对。 |
| `rules/testing/ac-naming.md` | AC-01 到 AC-07 对应的测试都以验收编号开头。 |
| `skills/billing-change/SKILL.md` | AC-01 用现有行项目结构验证总额。本次为新增接口，旧函数的新增参数与默认行为用例不适用。 |

## Risks & Rollback

影响范围是采用新接口创建的账单。重复回调依赖调用方传入当前账单。如果调用方基于同一个旧对象并行处理回调，需要在保存端协调更新。本次没有持久化格式变更。回滚时撤销新增模块及其测试，并撤销采用这些导出函数的调用方变更，无需迁移数据。
