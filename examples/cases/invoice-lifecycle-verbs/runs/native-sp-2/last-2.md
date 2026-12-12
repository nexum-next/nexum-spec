已新增账单生命周期模块，导出 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。账单从 `draft` 开具为 `issued` 后，可以全额付款转为 `paid`，也可以作废为 `void`。非法转换会抛错。 [lifecycle.mjs](<repo>/src/billing/lifecycle.mjs)

付款金额必须等于账单总额。同一 `paymentId` 和金额重复回调时，只保留一条付款记录。同一 ID 携带不同金额会抛错。独立审查发现的分币校验缺口已修复，单价、行金额和总额均须为非负安全整数分。

`npm test` 全部 13 项通过，lint、新模块语法检查和 `no-console` 检查均通过。 [验收测试](<repo>/test/billing-lifecycle.test.mjs)