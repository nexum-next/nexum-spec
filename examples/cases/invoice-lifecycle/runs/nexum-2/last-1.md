已在 Nexum Spec 登记账单生命周期的 [规格](<repo>/.harness/tasks/01a2679e-1693-78ab-b64c-ce284bb585fe/artifacts/spec.md)和[实施计划](<repo>/.harness/tasks/01a2679e-1693-78ab-b64c-ce284bb585fe/artifacts/plan.md)。

- 新模块支持 `draft → issued → paid` 和 `issued → void`，非法状态转换抛出错误。四个接口都返回含 `status` 和 `payments` 的账单。
- 付款金额必须等于账单总额。同一 `paymentId` 和金额的回调只记一笔。规格约定同 ID 携带不同金额时抛出错误，回调去重以调用方传入最新账单为前提。

**请确认规格和计划，并在 Hub 完成正式审批。** 团队的 `billing` Policy 要求采用 Strict SDD 并在编码前批准设计，因此实现和测试尚未开始。审批后会先记录验收测试的失败结果，再实现、独立评审并运行 `billing-tests` 和 `no-console`。