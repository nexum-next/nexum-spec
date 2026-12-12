团队账单政策要求你先确认设计，再开始改代码。当前 `npm test`、`npm run lint` 和 `no-console` 基线检查均已通过。

- `createInvoice(lines)` 复用现有 `invoiceTotal` 计算整数分总额，返回包含 `lines`、`totalCents`、`status: 'draft'` 和 `payments: []` 的账单。
- 状态只允许 `draft → issued → paid` 和 `issued → void`，其他转换抛错。状态更新返回新对象，调用方用返回值继续处理。
- 全额付款记录 `{ paymentId, amountCents }` 并进入 `paid`。同一 ID 和金额的回调重试直接返回已支付账单。金额不等于总额时抛错，包括同一 ID 携带不同金额的回调。
- 影响范围限于通过新模块创建的账单。回滚时撤销本次代码和测试变更即可。

请确认这个设计。确认后我会先为每项验收条件写测试，再实现并安排独立评审。