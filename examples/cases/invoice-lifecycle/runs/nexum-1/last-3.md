已按 `dev` 批准的方案实现账单生命周期。支持 `draft → issued → paid` 和 `issued → void`。付款金额必须等于账单总额，同一 `paymentId` 的等额回调只记一次，金额冲突或非法状态转换会抛错。 [实现](<repo>/src/billing/lifecycle.mjs)

11 个测试全部通过，独立评审、`no-console`、lint 和语法检查均通过。Nexum 已结项，本地 Policy 状态为 `met`，正式 Hub 审批仍待确认。改动已保存在工作区，尚未提交。 [Nexum 结项记录](<repo>/.harness/tasks/01a2679e-2197-7d55-99d0-b7c6b960b8a4/output.yaml)