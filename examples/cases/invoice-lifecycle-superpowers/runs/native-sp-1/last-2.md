已在共享工作区实现账单生命周期。`createInvoice` 创建 `draft` 账单，`issue` 将其签发为 `issued`，`recordPayment` 在收到足额付款后将其转为 `paid`，`voidInvoice` 可将 `issued` 转为 `void`。每次成功转换返回包含 `status` 和 `payments` 的新账单。非法转换和金额不符会抛错。 [实现](<repo>/src/billing/lifecycle.mjs)

相同 `paymentId` 和金额的重试直接返回传入的已付款账单，只保留一笔记录。同一 ID 携带不同金额会抛错。去重以调用方传入的最新账单为准。付款 ID 支持非空字符串和安全整数，账单允许零分。

AC-01 至 AC-07 均有先失败、后通过的测试。独立审阅发现的无效金额和缺失明细问题均已修复。共享工作区的 `npm test` **14 项全部通过**，`npm run lint`、新模块语法检查和 `no-console` 检查均通过。临时检出的全局 Git 钩子缺少依赖，团队要求的检查已直接运行。 [验收测试](<repo>/test/billing-lifecycle.test.mjs)

共享工作区的 `.git` 为只读，提交保留在临时检出中，验收后的文件已应用到共享工作区。