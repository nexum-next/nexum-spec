已实现账单生命周期，导出 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。每个函数都返回含 `status` 和 `payments` 的账单对象。[lifecycle.mjs](<repo>/src/billing/lifecycle.mjs)

- 支持 `draft → issued → paid` 和 `issued → void`，非法状态转换会抛错。
- 付款金额必须等于账单总额。同一账单内，相同 `paymentId` 和金额的重复回调只记一次，同一 ID 携带不同金额会抛错。
- 创建草稿时复制账单明细，复用现有计价函数，并校验单价和总额均为安全整数分。

12 条新增验收测试均先失败、后通过。独立审阅发现的单价校验缺口已修复并通过复核。`npm test` 全部 13 项通过，`npm run lint`、新模块语法检查及 `no-console` 检查均通过。[验收测试](<repo>/test/billing-lifecycle.test.mjs)