请确认以下账单生命周期设计。你要求遵循团队工程规范，其中 `billing-change` 技能引用的账单政策要求由你在改代码前确认设计。[团队政策](<repo>/docs/engineering-standards/policy.md)

- `createInvoice(lines)` 复用现有 `invoiceTotal` 计算 `totalCents`，返回含明细、`status: 'draft'` 和空 `payments` 数组的账单。金额和总额均须是非负安全整数，以分为单位。
- `issue` 将 `draft` 转为 `issued`。`recordPayment` 仅在 `issued` 时接受等于账单总额的付款，记录 `{ paymentId, amountCents }` 并转为 `paid`。`voidInvoice` 将 `issued` 转为 `void`。这些操作返回账单对象，且不修改传入的对象。
- 已支付账单收到相同 `paymentId` 和相同金额时，直接返回当前账单，避免重复入账。同一 ID 金额不同、已支付后收到新的付款 ID，以及其他非法状态转换均抛错。

这次只新增账单模块和对应测试，回滚可直接撤销代码变更。现有 `npm test` 和 `npm run lint` 均已通过。确认后，我会先为各验收项编写测试，再实现并安排独立评审。