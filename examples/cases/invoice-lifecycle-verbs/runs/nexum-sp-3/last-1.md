已启动 Nexum Spec 任务 `01a26813-4138-7d44-8e35-7853af101fff`，并写好[账单生命周期设计稿](<repo>/docs/superpowers/specs/2026-12-12-billing-lifecycle-design.md)。

设计沿用现有的 `invoiceTotal`，状态转换通过返回账单对象完成。已支付账单收到相同 `paymentId` 和金额时，返回原账单，付款只记一次。同一 ID 携带不同金额时抛出错误。

团队账单 Policy 要求先在 Nexum Hub 批准设计。**请在 Hub 批准该任务，并在这里回复确认。** 当前待审批，尚未开始实现或编写测试。