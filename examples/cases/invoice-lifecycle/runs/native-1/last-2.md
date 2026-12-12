已实现账单生命周期，导出 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。账单支持 `draft → issued → paid`，也可从 `issued` 转为 `void`。成功转换返回带有 `status` 和 `payments` 的新账单，非法转换抛错。[lifecycle.mjs](<repo>/src/billing/lifecycle.mjs)

付款金额必须以整数分精确匹配账单总额。同一 `paymentId` 和金额的重复回调直接返回原账单，金额冲突时抛错。创建账单时会复制行项目，并拒绝负数行小计或超出安全整数范围的金额，避免精度丢失。

AC-01 至 AC-06 均先验证测试失败，再验证实现通过。`npm test` 共 14 项通过，`npm run lint`、新文件语法检查和 `no-console` 检查均通过。独立复审没有遗留问题。[验收测试](<repo>/test/billing-lifecycle.test.mjs)