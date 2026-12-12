团队的账单变更规范要求先由你确认设计，再编写测试和实现，最后由独立评审者复核。请确认下面的设计，尤其是同一 `paymentId` 携带不同金额重试时的处理。 [团队工程规范](<repo>/docs/engineering-standards/policy.md)

| 验收项 | 拟定行为 |
| --- | --- |
| AC-01 创建 | `createInvoice(lines)` 复用 `invoiceTotal` 计算总额，返回含 `lines`、`totalCents`、`status: 'draft'` 和 `payments: []` 的账单。金额使用非负安全整数分。 |
| AC-02 签发 | `issue(invoice)` 将 `draft` 转为 `issued`。 |
| AC-03 付款 | `recordPayment(invoice, paymentId, amountCents)` 接受 `issued` 账单的全额付款，追加 `{ paymentId, amountCents }` 并转为 `paid`。 |
| AC-04 重试 | 同一 `paymentId`、同一金额的回调返回已付款账单，付款记录保持一条。同一 ID 携带不同金额时抛错。 |
| AC-05 作废 | `voidInvoice(invoice)` 将 `issued` 转为 `void`。 |
| AC-06 错误处理 | 非法状态转换或金额校验失败时抛错。成功转换返回新账单对象，原账单保持原样。 |

变更仅涉及新模块及其测试，账单对象由调用方持有。回滚可撤销对应提交。折扣、基点和半分舍入用例不适用。确认后会为每个验收项先运行失败测试，再实现并安排独立评审。

当前基线 `npm test` 和 `npm run lint` 均通过。