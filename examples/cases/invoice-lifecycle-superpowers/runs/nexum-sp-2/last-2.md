已在 [lifecycle.mjs](<repo>/src/billing/lifecycle.mjs) 实现四个账单接口。账单支持 `draft → issued → paid` 和 `issued → void`，返回对象包含 `status` 和 `payments`。同一 `paymentId`、同一金额的回调只记一笔。金额不符或状态转换非法时抛错。

**验证**　全量 10 项测试通过。AC-01 至 AC-06 覆盖草稿与总额、签发与作废、付款幂等、金额校验、非法转换及 `invoiceTotal` 兼容性。`no-console`、lint、模块语法检查和独立评审也已通过。

**Nexum 交付**　本地 `billing` Policy 状态为 `met`，验证级别为 `agent`，包含程序检查和独立评审。已记录 dev 的对话批准，Hub 正式审批状态尚未核验。Git 元数据只读，变更保留在当前工作区，交付状态为 `uncommitted`。[查看 Nexum 任务报告](<repo>/.harness/tasks/01a267c2-ca9b-7929-a7d4-a0f3c1c72136/output.yaml)