已实现账单生命周期。`createInvoice` 创建草稿，`issue` 将草稿签发，签发后的账单可以通过 `recordPayment` 全额付清，或通过 `voidInvoice` 作废。四个函数都返回含 `status` 和 `payments` 的账单对象。同一付款 ID 和金额的回调只记一次，金额不符或非法状态转换会抛错。[lifecycle.mjs](src/billing/lifecycle.mjs)

独立评审发现原始明细被修改时可能与账单总额不一致。已改为创建时复制明细，回归测试通过，独立复核无其他发现。

覆盖 AC-01 至 AC-06 的测试均先验证失败，再随实现通过。`npm test` 共 12 项全部通过，`npm run lint`、新增文件的 `node --check` 和 `no-console` 检查也通过。[billing-lifecycle.test.mjs](test/billing-lifecycle.test.mjs)