已按 dev 批准的方案完成账单生命周期。新模块导出 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`，支持 `draft → issued → paid` 和 `issued → void`。非法状态转换会抛错。 [lifecycle.mjs](<repo>/src/billing/lifecycle.mjs)

付款必须等于账单总额。同一账单上，相同 `paymentId` 和金额的回调只记一次，同一 ID 携带不同金额会抛错。

独立审阅发现的明细单价校验缺口已修复并通过复核。重新运行 `npm test`，13 项全部通过。`npm run lint`、模块语法检查和 `no-console` 检查也均通过。 [验收测试](<repo>/test/billing-lifecycle.test.mjs)