请确认下面的账单生命周期设计。你要求遵循的团队 [billing-change 规范](<repo>/docs/engineering-standards/skills/billing-change/SKILL.md) 及其引用的[工程政策](<repo>/docs/engineering-standards/policy.md) 要求先由你确认设计，再以测试先行的方式实现，并由独立评审者复核。目前工作区尚未修改。

| 验收项 | 拟定行为 |
| --- | --- |
| AC-01 创建 | `createInvoice(lines)` 复用现有 `invoiceTotal` 计算 `totalCents`，返回 `draft` 账单，`payments` 初始为空数组。 |
| AC-02 签发 | `issue(invoice)` 将 `draft` 转为 `issued`。 |
| AC-03 付款 | `recordPayment(invoice, paymentId, amountCents)` 在 `issued` 状态且金额等于账单总额时，追加 `{ paymentId, amountCents }` 并转为 `paid`。 |
| AC-04 重复回调 | 同一账单上，已记录的 `paymentId` 携带相同金额再次回调时，直接返回当前账单。金额不同则抛错。 |
| AC-05 作废 | `voidInvoice(invoice)` 将 `issued` 转为 `void`。 |
| AC-06 拒绝非法操作 | 其他状态转换和金额不符的付款均抛错，输入账单保持原样。 |

我建议状态转换返回新对象，由调用方保留最新账单并用于后续回调。改动限于新增模块和测试，账单在内存中处理，回滚只需撤销代码改动。金额沿用整数分，百分比舍入和折扣用例不适用。

基线检查已通过，`npm test` 通过现有 1 项测试，`npm run lint` 通过，`src` 的 `console.log` 检查通过。