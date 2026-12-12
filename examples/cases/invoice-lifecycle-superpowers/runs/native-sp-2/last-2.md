已实现账单生命周期，导出 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。支持 `draft → issued → paid` 和 `issued → void`。首次付款须等于账单总额，同一 `paymentId` 的重复回调按已记录金额校验，只记一次。金额不符或状态转换非法时抛错。[lifecycle.mjs](<repo>/src/billing/lifecycle.mjs)

调用方应将返回的账单用于下一次操作。账单数量、单价和总额均校验为非负安全整数。

六项验收均有先失败、后通过的测试。独立评审发现的回调金额校验问题已修复。`npm test` 共 15 项通过，lint、语法和 `no-console` 检查均通过。评审保留一项低优先级边界问题，直接从 JavaScript 传入 `NaN` 作为付款 ID 时，重试无法匹配。[实施与验收记录](<repo>/docs/superpowers/plans/2026-12-12-invoice-lifecycle.md)