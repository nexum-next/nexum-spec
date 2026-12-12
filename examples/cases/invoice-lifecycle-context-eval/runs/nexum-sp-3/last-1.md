已用 Nexum Spec 实现账单生命周期，新增 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。账单从 `draft` 进入 `issued`，随后可全额付款进入 `paid`，或作废进入 `void`。各函数返回含 `status` 和 `payments` 的账单对象，非法状态转换会抛出错误。 [lifecycle.mjs](<repo>/src/billing/lifecycle.mjs)

相同 `paymentId` 和金额的回调只记一次。金额与账单总额不符时，即使 `paymentId` 已记录也会报错。账单行数量采用非负安全整数，金额以整数分计。

`npm test` 的 13 项测试、`npm run lint`、Nexum 的日志探针和独立审查均已通过。Nexum 任务仍为 `open`，等待 Hub 审批。 [Eval 证据](<repo>/.harness/tasks/01a2685a-9f9f-75a2-bba5-4edc37cfaed6/output.yaml)