账单生命周期已按 dev 批准的方案完成，支持创建、签发、全额付款和作废。重复付款回调只记一次，金额不符或状态转换非法时会抛错。[查看实现](<repo>/src/billing/lifecycle.mjs)

16 项测试和独立评审均已通过，Nexum 已记录批准并结案。`.git` 在沙箱中为只读，变更保留在当前工作区，尚未提交。[交付记录](<repo>/.harness/tasks/01a267c2-c716-7559-bc19-7e46f08ccf46/output.yaml)