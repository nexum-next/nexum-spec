已新增账单生命周期，导出 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。账单支持 `draft → issued → paid` 和 `issued → void`。各操作返回包含 `status` 和 `payments` 的账单，非法转换抛错。 [实现](<repo>/src/billing/lifecycle.mjs)

付款必须等于账单总额。已记录的 `paymentId` 以相同金额重试时只保留一笔，金额不同时抛错。独立评审发现的单价校验和明细引用问题均已修复，并补了回归测试。 [验收与评审记录](<repo>/docs/superpowers/plans/2026-12-12-billing-lifecycle.md)

`npm test` 全部 15 项通过，`npm run lint`、语法检查和 `no-console` 检查均通过。由于 `.git` 为只读，改动保留在工作区。