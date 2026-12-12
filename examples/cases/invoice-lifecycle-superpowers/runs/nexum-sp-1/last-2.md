已实现账单生命周期，导出 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。每个函数都返回包含 `status` 和 `payments` 的账单对象。[实现代码](<repo>/src/billing/lifecycle.mjs)

- **AC-01、AC-02** 覆盖草稿创建、签发和全额付款 `draft → issued → paid`。
- **AC-03、AC-04** 覆盖同一付款 ID 的重复回调。金额一致时只记一次，金额冲突或实付不等于总额时抛错。
- **AC-05、AC-06** 覆盖 `issued → void`、非法状态转换、整数分校验和零分账单。

`npm test` 的 11 项测试全部通过，`no-console`、`npm run lint` 和新模块语法检查也通过。独立评审确认半分舍入问题已修复。字符串付款 ID 已覆盖序列化后的重试，对象和 `NaN` 作为 ID 的重试语义仍未定义。

Nexum 已记录 `dev` 的设计批准、测试先失败后通过的证据，以及独立评审结论。本地 `billing` 策略状态为 `met`，改动保留在工作区，交付状态为 `uncommitted`。[Nexum 交付报告](<repo>/.harness/tasks/01a267c2-c8bc-7c57-8b02-60b02a721f66/output.yaml)