# 账单生命周期设计

dev 于 2026-12-12 批准此设计。

## 接口与范围

新增 `src/billing/lifecycle.mjs`，导出 `createInvoice(lines)`、`issue(invoice)`、`recordPayment(invoice, paymentId, amountCents)` 和 `voidInvoice(invoice)`。账单对象包含 `lines`、`totalCents`、`status` 和 `payments`。付款记录使用 `{ paymentId, amountCents }`。

状态转换返回新对象，调用者用返回值处理下一次操作。与原地修改相比，这能让调用者在操作报错时继续使用原账单，也能保留先前的账单状态。付款去重以传入的最新账单为准。

## 验收标准

| 编号 | 行为 |
| --- | --- |
| AC-01 | 创建 `draft` 账单，付款列表为空。使用 `invoiceTotal` 计算总额，并保留创建时的明细。单价、明细小计和账单总额须为非负的安全整数分。 |
| AC-02 | `issue` 将 `draft` 转为 `issued`。 |
| AC-03 | `recordPayment` 为 `issued` 账单记录一笔等于总额的付款，并将状态转为 `paid`。 |
| AC-04 | 已记录的 `paymentId` 和相同金额再次回调时，返回当前账单。相同 ID 携带不同金额时抛错。 |
| AC-05 | `voidInvoice` 将 `issued` 转为 `void`。 |
| AC-06 | 其他状态转换和金额不匹配的付款抛错，保留输入账单的内容。 |

## 金额规则

沿用现有的 `qty × unitCents` 明细求和，以整数分保存总额。独立审阅后依据金额规范补充了明细金额校验，避免非整数单价或负数抵消掩盖计算误差。团队对百分比金额的规则是 `Math.round(amountCents * bps / 10000)`，按账单小计只舍入一次。此次沿用整数分求和，恰好半分的舍入、超额折扣、未知折扣码及省略新增可选折扣参数的用例均不适用。

## 风险与回滚

改动影响通过新模块创建的账单和传入该模块的付款回调。先前版本的账单总额函数保留原签名，本次范围限于内存对象和新增接口。回滚时撤销此次变更，数据迁移不适用。
