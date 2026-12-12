请确认下面的账单生命周期设计。团队资金代码规范要求由你先确认设计，再写验收测试和实现，最后由独立评审者检查。[团队规范](<repo>/docs/engineering-standards/policy.md)

| 验收项 | 拟定行为 |
| --- | --- |
| AC-01 创建 | `createInvoice(lines)` 复用 `invoiceTotal(lines)` 计算整数分总额，返回含 `lines`、`totalCents`、`status: 'draft'` 和空 `payments` 数组的账单。 |
| AC-02 开具 | `issue(invoice)` 将 `draft` 转为 `issued`。 |
| AC-03 付款 | `recordPayment(invoice, paymentId, amountCents)` 要求付款金额等于账单总额，追加一条 `{ paymentId, amountCents }` 并转为 `paid`。金额不符时抛错。 |
| AC-04 重复回调 | 同一账单已记录相同 `paymentId` 且金额正确时，返回当前账单。相同 ID 携带不同金额时抛错。 |
| AC-05 作废 | `voidInvoice(invoice)` 将 `issued` 转为 `void`。 |
| AC-06 非法转换 | 其余状态转换均抛错，包括对 `paid` 账单使用新付款 ID。状态更新通过返回值交给调用方，保留传入对象。 |

金额沿用现有整数分求和。团队百分比规则为 `Math.round(amountCents * bps / 10000)`，在账单小计上只做一次半入舍入。本次生命周期的半分舍入、折扣封顶、未知折扣码和新增可选参数用例均不适用。

影响范围是通过新模块创建的账单。模块只处理内存对象，回滚可撤销新增模块和测试。确认后我会按 AC 逐项先跑失败测试，再实现，并运行 `npm test`、`npm run lint`、新模块语法检查和 `no-console` 检查。当前仓库的基线测试、lint 和 `no-console` 检查均通过。