已在共享工作区新增账单生命周期模块。它支持 `draft → issued → paid` 和 `issued → void`。付款必须等于账单总额。同一 `paymentId` 和金额的回调只记一次，金额冲突或非法状态转换会抛错。每个函数都返回含 `status` 和 `payments` 的账单对象。 [实现](<repo>/src/billing/lifecycle.mjs)

AC-01 至 AC-06 均已按测试先行验证，独立代码评审已通过。`npm test` 共 13 项通过，`npm run lint` 和新文件的语法检查均通过，`no-console` 检查无匹配。 [验收与评审记录](<repo>/docs/superpowers/plans/2026-07-27-invoice-lifecycle.md)

变更已带回共享工作区，提交保留在隔离检出中。