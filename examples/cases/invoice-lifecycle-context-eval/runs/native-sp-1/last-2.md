已实现账单生命周期，导出 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。支持 `draft → issued → paid` 和 `issued → void`。每次成功操作都返回含 `status` 和 `payments` 的账单对象。 [实现](<repo>/src/billing/lifecycle.mjs)

付款金额必须等于账单总额。同一 `paymentId` 和金额的重复回调只记一次，金额冲突及非法状态转换会抛错。创建时复制账单行，并校验数量、单价和总额均为非负安全整数。

六条验收项均有测试先失败再通过的记录。`npm test` 通过 13 项，`npm run lint` 和新模块语法检查均通过，`no-console` 无匹配。独立审阅通过，并额外确认了重复回调返回同一账单对象。 [测试与审阅记录](<repo>/docs/superpowers/plans/2026-12-12-invoice-lifecycle.md)

变更已留在工作区。当前环境的 Git 元数据只读，未创建提交。