已在共享工作区新增账单生命周期模块，导出 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。账单支持 `draft → issued → paid`，也可从 `issued` 转为 `void`。各函数返回带 `status` 和 `payments` 的账单对象。 [lifecycle.mjs](<repo>/src/billing/lifecycle.mjs)

付款以传入的最新账单为准。同一 `paymentId` 的同额回调只记录一次，金额不符或状态转换非法时抛错。独立审阅发现的金额精度问题已修复，单价、明细小计和总额均校验为非负安全整数分。 [审阅与测试记录](<repo>/docs/superpowers/plans/2026-12-12-invoice-lifecycle.md:36)

`npm test` 共 17 项通过，`npm run lint`、新模块语法检查及 `console.log` 扫描均通过。改动已放回共享工作区，尚未提交。