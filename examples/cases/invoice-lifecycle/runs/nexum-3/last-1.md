已用 Nexum Spec 的 Strict SDD 建立任务并登记[规格](<repo>/.harness/tasks/01a2679e-1582-72e0-af84-afeb2d4ee927/artifacts/spec.md)和[实现计划](<repo>/.harness/tasks/01a2679e-1582-72e0-af84-afeb2d4ee927/artifacts/plan.md)。

新模块将支持 `draft → issued → paid` 和 `issued → void`。各操作返回带 `status` 和 `payments` 的账单，付款金额必须等于创建时计算的总额，非法转换抛错。对重复回调，建议相同 `paymentId` 和金额只入账一次，同一 `paymentId` 携带不同金额时抛错。范围限于账单对象，持久化和跨进程去重留在本次范围之外。

**请确认是否批准这份规格和计划。** Strict SDD 要求先取得你的明确决定，团队 `billing` Policy 还要求在 Hub 完成正式批准。批准后将先写测试并记录预期失败，再实现模块、进行独立评审并运行必需检查。