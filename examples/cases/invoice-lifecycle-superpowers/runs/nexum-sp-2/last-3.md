已按 dev 批准的方案完成[账单生命周期](<repo>/src/billing/lifecycle.mjs)。四个接口支持草稿、签发、全额付款和作废。同一付款回调只入账一次，金额不符或状态转换非法时会抛错。

刚重新运行全量测试，10 项全部通过。Nexum 已记录 dev 的对话批准、独立评审和全部检查结果，本地 `billing` Policy 状态为 `met`。改动保留在当前工作区，尚未提交，Hub 正式审批状态尚未核验。[Nexum 任务报告](<repo>/.harness/tasks/01a267c2-ca9b-7929-a7d4-a0f3c1c72136/output.yaml)