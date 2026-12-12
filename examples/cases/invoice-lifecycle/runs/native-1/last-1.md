请确认以下规格和实施计划。团队的 `billing-change` 技能要求按 Strict 流程先由你确认，再开始改代码。[团队工程规范](docs/engineering-standards/policy.md)

- **AC-01** `createInvoice(lines)` 复用现有 `invoiceTotal`，返回含 `lines`、`totalCents`、`status: 'draft'` 和空 `payments` 数组的账单。
- **AC-02** `issue(invoice)` 只允许 `draft → issued`。
- **AC-03** `recordPayment(invoice, paymentId, amountCents)` 只接受与账单总额相等的整数分，记录 `{ paymentId, amountCents }`，并将账单从 `issued` 转为 `paid`。
- **AC-04** 已付款账单收到同 ID、同金额的回调时，直接返回原账单。相同 ID 的回调金额有冲突时抛错。
- **AC-05** `voidInvoice(invoice)` 只允许 `issued → void`。
- **AC-06** 其他非法状态转换抛错。成功转换返回新对象，失败保留原账单。

确认后，我会先为各验收条件写测试并验证失败，再实现 `src/billing/lifecycle.mjs`，运行测试、语法检查和 `no-console` 检查，然后进行独立评审。变更只影响调用新模块的账单，回滚可直接撤销代码变更。折扣、百分比和半分舍入用例不适用。

目前仓库的基线检查均通过，工作区尚未修改。