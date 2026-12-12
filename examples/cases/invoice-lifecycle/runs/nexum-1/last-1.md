已用 Nexum Spec 创建任务并登记 [规格](<repo>/.harness/tasks/01a2679e-2197-7d55-99d0-b7c6b960b8a4/artifacts/spec.md)和[实施计划](<repo>/.harness/tasks/01a2679e-2197-7d55-99d0-b7c6b960b8a4/artifacts/plan.md)。**当前等待设计审批。**

- 新模块将支持 `draft → issued → paid` 和 `issued → void`。每次操作返回包含 `status` 和 `payments` 的账单，非法转换抛错。
- 建议创建时沿用现有逻辑计算 `totalCents`，允许零分账单以零分结清。同一个 `paymentId` 和金额重复提交只记一次，同一 ID 携带不同金额时抛错。
- 实现范围限于账单模块和自动化测试。测试会重点验证重复回调和错误金额，避免重复入账或错误结清。

请明确批准规格和计划，或指出要修改的地方。团队 `billing` Policy 要求编码前完成 Hub 审批。审批后将先记录测试失败，再实现功能、做独立评审，并运行 `billing-tests` 和 `no-console`。