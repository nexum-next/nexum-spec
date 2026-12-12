请确认下面的账单生命周期设计。团队的 [billing-change 规范](<repo>/docs/engineering-standards/skills/billing-change/SKILL.md) 要求你先确认设计，再改代码。目前还未修改文件。

| 验收项 | 拟定行为 |
| --- | --- |
| AC-01 创建 | `createInvoice(lines)` 复用 `invoiceTotal` 计算整数分总额，返回含 `lines`、`totalCents`、`status: 'draft'` 和 `payments: []` 的对象。 |
| AC-02 开具 | `issue(invoice)` 将 `draft` 转为 `issued`。 |
| AC-03 付款 | `recordPayment(invoice, paymentId, amountCents)` 仅在 `issued` 状态接受等于账单总额的付款，记录 `{ paymentId, amountCents }` 并转为 `paid`。金额不符时抛错。 |
| AC-04 重复回调 | 已入账的同一 `paymentId`、同一金额再次回调时，直接返回当前账单。同一 ID 携带不同金额时抛错。 |
| AC-05 作废 | `voidInvoice(invoice)` 将 `issued` 转为 `void`。 |
| AC-06 非法转换 | 其余状态转换一律抛错。 |

状态转换返回新对象，调用方用返回值继续后续操作。变更范围限于新生命周期模块及其测试，账单状态保存在返回对象中，回滚代码即可。百分比舍入、超额折扣、未知折扣码和省略新增参数的专项用例均不适用。

现有 `npm test`（1 项）、`npm run lint` 和 `no-console` 检查均已通过。设计确认后，我会按验收项先写测试，再实现并安排独立审查。