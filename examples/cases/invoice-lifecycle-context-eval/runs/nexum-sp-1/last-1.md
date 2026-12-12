已新增 [账单生命周期模块](<repo>/src/billing/lifecycle.mjs)，导出 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。账单支持 `draft → issued → paid` 和 `issued → void`，每次成功操作都返回包含 `status` 和 `payments` 的账单对象。

付款金额必须等于账单总额。同一 `paymentId` 以相同金额重试只记一笔，金额不符或状态转换非法时会抛错。账单明细数量和金额均按非负安全整数校验。

`npm test` 全部 12 项通过，`npm run lint` 通过。Nexum 的测试和源码检查均通过，独立评审也已通过。账单审批尚未记录，任务状态仍为 `open`。[Nexum 验证记录](<repo>/.harness/tasks/01a2685b-72e5-7192-99f1-39149d709b9d/output.yaml)