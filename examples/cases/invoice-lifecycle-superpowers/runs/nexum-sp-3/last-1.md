账单生命周期的设计已登记到 Nexum Spec，等待你批准后开始实现。[查看设计与验收条件](<repo>/docs/superpowers/specs/2026-12-12-invoice-lifecycle-design.md)

设计支持 `draft → issued → paid` 和 `issued → void`。创建账单时复用现有的 `invoiceTotal` 并保存总额。付款必须等于总额。同一 `paymentId` 和金额重复回调只保留一条付款记录，金额冲突或非法状态转换会抛错。

团队规则要求全程使用整数分、兼容现有总额接口、使用合成测试数据，并为每条验收条件记录先失败后通过的测试证据。正式流程要求在 Hub 完成代码变更前的审批，交付前通过 `billing-tests`、`no-console` 和独立评审。

请确认是否批准这份设计。