已按 dev 批准的方案完成。新增的 [账单生命周期模块](<repo>/src/billing/lifecycle.mjs)支持 `draft → issued → paid` 和 `issued → void`。付款必须等于账单总额，同 ID 同金额的回调只记一次，金额冲突和非法状态转换会抛错。

刚复跑的 11 项测试和 lint 均通过。独立评审已通过，Nexum 已记录批准与验证结果。代码在工作区，尚未提交，Hub 正式审批状态待确认。 [Nexum 交接记录](<repo>/.harness/tasks/01a2679e-1693-78ab-b64c-ce284bb585fe/output.yaml)