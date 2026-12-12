建议在 `src/billing/lifecycle.mjs` 新增四个函数，复用现有的 `invoiceTotal(lines)` 计算总额。状态操作返回更新后的账单对象，保留原对象。

| 验收项 | 预期行为 |
|---|---|
| AC-01 创建 | `createInvoice(lines)` 返回 `draft` 账单，包含 `lines`、`totalCents` 和空的 `payments` 数组。金额以非负安全整数分表示。 |
| AC-02 签发 | `issue(invoice)` 将 `draft` 转为 `issued`。 |
| AC-03 付款 | `recordPayment(invoice, paymentId, amountCents)` 仅在金额等于账单总额时，将 `issued` 转为 `paid`，并记录 `{ paymentId, amountCents }`。 |
| AC-04 重试 | 同一 `paymentId`、同一金额的回调返回已付款账单，仍只有一条付款记录。同一 ID 携带不同金额时抛出错误。 |
| AC-05 作废 | `voidInvoice(invoice)` 将 `issued` 转为 `void`。 |
| AC-06 非法操作 | 其余状态转换均抛出错误，包括用新 `paymentId` 对已付款账单再次付款。 |

这次只新增模块 API，范围内没有持久化变更，可以通过撤销代码回滚。每条验收项都会先写测试并确认失败，再实现并运行全量测试，最后安排独立审阅。当前基线 `npm test` 和 `npm run lint` 均通过，`src` 中未发现 `console.log`。

团队账单规范要求你在改代码前确认设计。请确认是否按上表实施，尤其是同一 `paymentId` 携带不同金额时抛错的处理。 [团队规范](<repo>/docs/engineering-standards/policy.md:4)