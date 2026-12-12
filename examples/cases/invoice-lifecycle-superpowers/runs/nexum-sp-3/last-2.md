已按批准的设计实现账单生命周期，新增 `createInvoice`、`issue`、`recordPayment` 和 `voidInvoice`。每个函数都返回包含 `status` 和 `payments` 的账单对象。[实现](<repo>/src/billing/lifecycle.mjs)

- **AC-01、AC-04** 覆盖 `draft → issued → paid`、`issued → void`，以及非法状态转换抛错。
- **AC-02、AC-03** 验证付款金额必须等于账单总额。同一 `paymentId` 的相同金额回调只记一次，金额冲突会抛错。
- **AC-05** 验证状态转换不修改输入账单，原有 `invoiceTotal(lines)` 调用保持兼容。

`npm test` 共 16 项通过，项目 lint、新模块语法检查、`no-console` 和独立评审均通过。Nexum 已记录 dev 的审批及两轮先失败后通过的测试证据，`billing` Policy 状态为 `met`，综合验证可信度为 `agent`。Hub 的正式审批状态未在当前环境核验。[Nexum 交付记录](<repo>/.harness/tasks/01a267c2-c716-7559-bc19-7e46f08ccf46/output.yaml)

变更保留在当前工作区。`.git` 在沙箱中为只读，交付状态为 `uncommitted`。