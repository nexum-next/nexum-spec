已创建 Nexum Spec 任务 `01a267c2-ca9b-7929-a7d4-a0f3c1c72136`，并登记了[账单生命周期设计](<repo>/docs/superpowers/specs/2026-12-12-invoice-lifecycle-design.md)。

设计覆盖四个接口、`draft → issued → paid`、`issued → void`、全额付款和非法转换校验。同一 `paymentId`、同一金额的重试只保留一笔付款。同一 ID 携带不同金额时抛错。

团队的 `billing` Policy 要求在改代码前通过 Nexum Hub 审批设计。当前停在审批阶段。请在 Hub 审批后告知我，我会继续实现、运行 `billing-tests` 和 `no-console`，并安排独立评审。