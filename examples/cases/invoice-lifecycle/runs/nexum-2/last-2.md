已实现账单生命周期。`createInvoice` 创建草稿，`issue` 签发账单，`recordPayment` 记录全额付款，`voidInvoice` 作废已签发账单。非法状态转换会抛错。同一 `paymentId` 和金额的回调只记一次，同 ID 金额冲突会抛错。 [lifecycle.mjs](<repo>/src/billing/lifecycle.mjs)

**验证通过。** 六项验收均有先失败、后通过的记录，覆盖建单与金额精度、签发与作废、全额付款、回调去重、非法转换，以及操作对原账单的影响。`billing-tests` 共 11 项通过，`no-console`、lint 和语法检查均通过。独立评审代理 `billing_reviewer` 复审通过。 [验收测试](<repo>/test/billing-lifecycle.test.mjs)

Nexum 本地 `billing` Policy 状态为 `met`，验证来自本地程序和独立代理，整体 `assurance` 为 `agent`。已记录 dev 的对话批准，Hub 正式审批状态待确认。交付物在工作区，尚未提交。 [Nexum 交接记录](<repo>/.harness/tasks/01a2679e-1693-78ab-b64c-ce284bb585fe/output.yaml)