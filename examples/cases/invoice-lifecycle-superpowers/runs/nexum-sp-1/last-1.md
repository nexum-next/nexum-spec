已创建 Nexum Spec 任务，并登记了[账单生命周期设计](<repo>/docs/superpowers/specs/2026-12-12-billing-lifecycle-design.md)。

设计支持 `draft → issued → paid` 和 `issued → void`。付款必须等于账单总额。同一 `paymentId` 和金额的重试只记一次，同一 ID 携带不同金额时抛错，非法状态转换也会抛错。

**请确认这份设计。** 团队的 `billing` 策略要求在编码前确认设计，正式审批由 Hub 记录。当前任务已停在设计确认点。