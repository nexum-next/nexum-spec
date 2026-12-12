账单改动按团队的 `billing-change` 和 Superpowers 流程执行。工程规范要求你先确认设计，再开始写代码。 [团队工程规范](<repo>/docs/engineering-standards/policy.md)

- **AC-01 创建草稿**。`createInvoice(lines)` 复用现有 `invoiceTotal` 按整数分计算 `totalCents`，返回包含 `lines`、`totalCents`、`status: 'draft'` 和空 `payments` 数组的账单。
- **AC-02 状态转换**。`issue` 将 `draft` 转为 `issued`，`recordPayment` 将 `issued` 转为 `paid`，`voidInvoice` 将 `issued` 转为 `void`。每次转换返回新对象，非法转换抛错。
- **AC-03 付款与重试**。付款金额必须严格等于 `totalCents`。首次成功付款追加 `{ paymentId, amountCents }`。相同 ID、相同金额的回调直接返回已付款账单，相同 ID 但金额不同则抛错。

改动仅涉及新增的生命周期模块及其测试，无数据迁移，回退时撤销对应改动即可。折扣和百分比舍入用例不适用。当前 `npm test` 和 `npm run lint` 均已通过。

请确认这个设计。确认后我会为每条验收标准先写测试，再实现并交由独立评审。