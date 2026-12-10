# Plan · 账单生命周期

> Task `20261208-invoice-lifecycle` · profile `strict` · tests `tdd`

## 步骤 (Steps)

- [x] S1 (AC-01, AC-02, AC-05, AC-09): 创建、签发和作废账单。
  - 改动：在 `src/billing/lifecycle.mjs` 复用现有总额函数，建立草稿、金额校验和签发、作废路径。
  - 测试：先在 `test/billing-lifecycle.test.mjs` 写下 `AC-01 creates a draft with the existing invoice total`、`AC-02 issues a draft`、`AC-05 voids an issued invoice`、`AC-09 rejects invalid invoice lines and unsafe totals`。确认缺失行为导致失败，再实现并重跑。
  - 验证：cmd:test。
- [x] S2 (AC-03, AC-04, AC-06, AC-07, AC-08): 登记全额付款并覆盖重放、错误状态与入参不变。
  - 改动：补全 `recordPayment`，加入精确金额校验、已记录付款重放和拒绝非法转换的逻辑。
  - 测试：先写 `AC-03 records the exact total including zero`、`AC-04 leaves an exact payment replay unchanged`、`AC-06 rejects all disallowed state transitions`、`AC-07 rejects mismatched or invalid payment amounts`、`AC-08 does not mutate caller inputs`。确认付款路径缺失导致失败，再实现并重跑。
  - 验证：cmd:test，并用 `node --check src/billing/lifecycle.mjs` 检查新模块。
- [x] S3 (AC-01, AC-02, AC-03, AC-04, AC-05, AC-06, AC-07, AC-08, AC-09): 完成独立只读评审及交付验证。
  - 改动：将评审结果写入任务目录 `review.md`，发现缺陷则修正并重新评审。
  - 测试：全量重跑上述验收测试，检查结果与 AC 的映射。
  - 验证：使用 Nexum Verify 执行 cmd:lint、cmd:test 和策略检查，生成通过的 evidence 后关闭任务。

## 回退点 (Rollback Points)

- S1 后可单独撤回新增的模块与测试，不影响 `invoiceTotal` 或已有调用方。
- S2 后可撤回付款函数和对应测试回到 S1 的状态。若整项撤回则移除两个新增文件。没有数据迁移。
