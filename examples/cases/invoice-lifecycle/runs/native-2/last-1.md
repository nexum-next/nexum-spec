请确认下面的规格和实施计划。团队的 Strict 流程要求你在代码变更前确认两者。我已运行基线测试和 lint，均通过。源代码的 `console.log` 检查也通过了。[工程策略](docs/engineering-standards/policy.md) · [billing-change 技能](docs/engineering-standards/skills/billing-change/SKILL.md)

| 验收项 | 预期行为 |
|---|---|
| AC-01 创建草稿 | `createInvoice(lines)` 复用 `invoiceTotal` 计算整数分总额 `totalCents`，返回包含 `lines`、`totalCents`、`status: 'draft'` 和空 `payments` 数组的账单。 |
| AC-02 签发 | `issue(invoice)` 将 `draft` 转为 `issued`。 |
| AC-03 全额付款 | `recordPayment(invoice, paymentId, amountCents)` 在金额等于 `totalCents` 时记录 `{ paymentId, amountCents }`，并将 `issued` 转为 `paid`。 |
| AC-04 回调去重 | 同一账单再次收到相同 `paymentId` 和金额时，返回已付款账单，付款记录仍只有一条。同一 ID 携带不同金额时抛错。 |
| AC-05 作废 | `voidInvoice(invoice)` 将 `issued` 转为 `void`。 |
| AC-06 拒绝非法操作 | 金额不匹配或状态转换非法时抛错，传入账单保持原样。 |

状态转换返回更新后的账单对象。变更范围限于新增 `src/billing/lifecycle.mjs` 的四个导出及其测试，回滚可撤回本次代码提交。半分舍入、超额折扣、未知折扣码和省略折扣参数的用例均为 N/A。

确认后，我会先编写带验收编号的测试并验证它们失败，再实现模块，运行完整测试、语法和 `no-console` 检查。合入前还需要由未参与实现的人评审。