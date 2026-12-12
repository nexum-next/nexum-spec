账单生命周期已按 dev 批准的方案完成，支持创建、签发、全额付款和作废。重复付款回调只记一次，金额不符或状态转换非法时会抛错。[查看实现](<repo>/src/billing/lifecycle.mjs)

16 项测试、lint 和独立评审均已通过，Nexum 已记录 dev 的批准，`billing` Policy 状态为 `met`。变更保留在当前工作区，`.git` 为只读，交付状态为 `uncommitted`。[交付记录](<repo>/.harness/tasks/01a267c2-c716-7559-bc19-7e46f08ccf46/output.yaml)