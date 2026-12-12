请确认下面的规格和实施计划。团队的 Strict 流程要求你在改代码前确认这两项，`billing-change` 技能要求为每条验收标准提供先失败、后通过的测试证据。[Strict 策略](docs/engineering-standards/policy.md) · [billing-change 技能](docs/engineering-standards/skills/billing-change/SKILL.md)

| 验收项 | 预期行为 |
|---|---|
| AC-01 创建 | `createInvoice(lines)` 返回含 `lines`、`totalCents`、`status: 'draft'` 和空 `payments` 的账单。账单总额复用 `invoiceTotal(lines)`。 |
| AC-02 开具 | `issue(invoice)` 将 `draft` 更新为 `issued`。 |
| AC-03 付款 | `recordPayment(invoice, paymentId, amountCents)` 接受 `issued` 账单的全额整数分付款，记录 `{ paymentId, amountCents }` 并将状态更新为 `paid`。金额不符时抛错。 |
| AC-04 重复回调 | 同一账单上，相同 `paymentId`、相同金额的回调再次到达时，返回当前账单，付款记录仍只有一条。同一 ID 携带不同金额时抛错。 |
| AC-05 作废 | `voidInvoice(invoice)` 将 `issued` 更新为 `void`。 |
| AC-06 非法转换 | 除上述转换和相同付款的重试外，其余状态操作均抛错。成功转换返回更新后的对象，保留输入账单。 |

**实施计划**　先编写并运行上述 AC 测试，记录失败结果，再实现 `src/billing/lifecycle.mjs` 的四个导出。实现后运行项目测试、lint、新模块语法检查和 `no-console` 检查，再交由未参与实现的审阅者检查。

**范围与回滚**　变更限于新模块和对应测试，影响通过新 API 创建的内存账单。回滚只需撤回这两个文件。折扣、百分比和半分舍入用例均不适用，因为生命周期复用现有总额计算，付款时只校验整数分金额。

当前基线 `npm test`、`npm run lint` 和 `no-console` 检查均通过。回复「确认」即可开始实施。