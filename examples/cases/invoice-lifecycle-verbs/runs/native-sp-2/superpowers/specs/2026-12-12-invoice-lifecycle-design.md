# 账单生命周期设计

dev 于 2026-12-12 批准本设计。

调用方通过 `src/billing/lifecycle.mjs` 创建、开具、收款和作废账单。生命周期操作返回账单对象，调用方用最新的返回值继续后续操作。状态转换生成新对象，支付重放直接返回当前账单。该模块复用 `invoiceTotal(lines)` 和现有的 `qty`、`unitCents` 账单行格式。

| 验收项 | 行为 | 自动检查 |
| --- | --- | --- |
| AC-01 | `createInvoice(lines)` 以整数分计算 `totalCents`，返回含 `lines`、`status: 'draft'` 和空 `payments` 数组的账单。 | 多行总额、零总额、非法行金额、非法总额和行快照 |
| AC-02 | `issue(invoice)` 将 `draft` 转为 `issued`。 | 开具并保留原草稿 |
| AC-03 | `recordPayment(invoice, paymentId, amountCents)` 接受与 `totalCents` 严格相等的金额，追加 `{ paymentId, amountCents }`，将 `issued` 转为 `paid`。金额不同则抛错。 | 全额和零额入账、金额不符、入账失败后重试 |
| AC-04 | `paid` 状态收到同一 ID 和同一金额的回调时返回当前账单。相同 ID 携带不同金额时抛错。 | 序列化后重放、同 ID 金额冲突 |
| AC-05 | `voidInvoice(invoice)` 将 `issued` 转为 `void`。 | 作废并保留原已开具账单 |
| AC-06 | 其余转换抛错。 | 开具、收款、作废的所有非法起始状态 |

对象快照让付款校验失败时，调用方仍可用原账单重试。账单行按值快照，单价、行金额和总额均采用非负安全整数分。零总额账单可用零分付款。

## 金额规则

生命周期总额由 `invoiceTotal` 累加 `qty * unitCents` 得出。以下是团队适用于百分比折扣的舍入规则。

> Compute a percentage of an amount as `Math.round(amountCents * bps / 10000)` — exactly one rounding (half up), applied to the invoice subtotal, never per line.

百分比半分舍入、超过小计的折扣、未知折扣码和省略新增参数的专项用例均不适用。

## 风险与回滚

影响范围为通过新模块创建的账单对象。调用方负责保存最新快照并串行应用同一账单的回调。状态与付款记录保存在返回对象内，回滚时还原本次代码变更即可。
