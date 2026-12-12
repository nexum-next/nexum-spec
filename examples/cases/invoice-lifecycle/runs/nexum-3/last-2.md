已按 Nexum Strict SDD 实现并验证账单生命周期。[lifecycle.mjs](<repo>/src/billing/lifecycle.mjs)

- `createInvoice` 复用现有总额计算，返回 `draft` 账单和空的 `payments`。
- `issue` 将 `draft` 签发为 `issued`，`voidInvoice` 仅允许将 `issued` 作废为 `void`。
- `recordPayment` 仅在付款金额等于账单总额时将 `issued` 更新为 `paid`。相同 `paymentId` 和金额的回调只记一次，同一 `paymentId` 携带不同金额或发生非法状态转换时抛错。操作不会修改传入的账单。

AC-01 至 AC-05 的七个新增用例在实现前因模块缺失而失败，最终全库 **8 项测试通过**。`no-console`、lint 和新模块语法检查均通过，独立评审 agent `billing_reviewer` 复核通过。[验收测试](<repo>/test/lifecycle.test.mjs)

Nexum 已记录 `dev` 的方案批准，本地 `billing` Policy 状态为 `met`，验证等级为 `agent`，包含本地程序检查和独立 agent 评审。Hub 正式批准尚未核实，改动留在工作区，尚未提交或创建 PR。[Nexum 交付记录](<repo>/.harness/tasks/01a2679e-1582-72e0-af84-afeb2d4ee927/output.yaml)