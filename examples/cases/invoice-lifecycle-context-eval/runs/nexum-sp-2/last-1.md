已新增账单生命周期模块，导出 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。每个函数返回包含 `status` 和 `payments` 的账单对象。账单可从 `draft` 转为 `issued`，再转为 `paid` 或 `void`。非法转换会抛错。[lifecycle.mjs](<repo>/src/billing/lifecycle.mjs)

付款金额必须等于账单总额，金额以非负安全整数分表示。同一 `paymentId` 和金额的重复回调只记一次，同一 ID 携带不同金额会抛错。

`npm test` 的 14 项测试全部通过，lint 和新模块语法检查也通过。Nexum Eval 的测试、探针和独立审阅均通过。账单策略仍为 `open`，等待 Hub 审批。[Nexum Eval 证据](<repo>/.harness/tasks/01a2685c-1efb-7e17-97f3-980ae73e3a5c/output.yaml)