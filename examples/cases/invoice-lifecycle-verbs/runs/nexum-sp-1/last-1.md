已创建 Nexum Spec 任务，并写好[账单生命周期设计](<repo>/docs/superpowers/specs/2026-12-12-billing-lifecycle-design.md)。

设计复用现有账单总额计算，支持 `draft → issued → paid` 和 `issued → void`。足额付款才会入账，非法状态转换会抛错。对重复回调，建议同一 `paymentId`、同一金额直接返回当前账单，同一 ID 携带不同金额则抛错。

**请确认这份设计。** Nexum 的 `billing` 策略要求在 Hub 审批后才能修改账单代码。当前实现和测试尚未开始。