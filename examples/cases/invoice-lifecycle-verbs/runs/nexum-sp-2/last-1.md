已启动 Nexum Spec 任务并写好[账单生命周期设计](<repo>/docs/superpowers/specs/2026-12-12-billing-lifecycle-design.md)。设计复用现有的 `invoiceTotal`，按整数分核对全额付款。相同 `paymentId` 和金额的重复回调只记一次，同一 ID 携带不同金额或发生非法状态转换时抛错。

现有 `npm test` 和 `npm run lint` 均通过。请确认设计，并在 Hub 审批任务 `01a26812-f088-7925-826b-6040ab7b31aa`。Nexum Spec 要求先确认设计，团队的 `billing` 策略要求取得 Hub 审批后才能开始实现。