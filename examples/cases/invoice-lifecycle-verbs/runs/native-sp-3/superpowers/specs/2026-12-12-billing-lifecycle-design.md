# 账单生命周期设计

dev 于 2026-12-12 在会话中批准设计。

## 范围

在 `src/billing/lifecycle.mjs` 新增 `createInvoice(lines)`、`issue(invoice)`、`recordPayment(invoice, paymentId, amountCents)` 和 `voidInvoice(invoice)`。账单对象包含 `lines`、`totalCents`、`status` 和 `payments`。状态转换返回新对象。调用方将最新账单对象传给下一次操作，付款记录随账单对象传递。

新模块在创建时复制明细数组和每一行，校验 `unitCents` 为安全整数，再复用 `invoiceTotal(lines)` 计算 `qty * unitCents` 的总和。总额必须是非负安全整数，付款金额按整数分比较。无需新增舍入。精确半分、折扣封顶、未知折扣码以及省略新增折扣参数的用例均不适用。

## 验收标准

| 编号 | 行为 | 自动验证 |
| --- | --- | --- |
| AC-01 | 创建 `draft` 账单，计算 `totalCents` 并初始化空 `payments`。 | 验证多行合计、状态、空付款记录、金额范围，以及修改原始明细后的账单。 |
| AC-02 | `draft → issued`、`issued → paid`、`issued → void`。其他状态转换抛错，已记录付款的回调按 AC-03 处理。 | 验证三个合法转换、其余状态与操作组合，以及转换前的账单。 |
| AC-03 | `amountCents` 必须等于 `totalCents`。全额付款追加 `{ paymentId, amountCents }`。已付款账单收到相同 ID 和金额时返回原账单，相同 ID 但金额不同则抛错。 | 验证首次付款、重复回调、同 ID 异常金额和少付、多付。 |

## 风险与回滚

只影响通过新模块创建的账单对象。重复回调用账单里的付款记录去重，调用方使用最新账单和稳定的付款 ID（例如支付方返回的字符串）。现有 `invoiceTotal` 接口及既有持久化格式保持兼容。回滚时撤销新增模块和测试对应的代码变更，无需数据迁移。
