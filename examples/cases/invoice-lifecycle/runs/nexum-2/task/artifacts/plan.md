# 账单生命周期实施计划

1. 规格和计划获批后，在 `test/billing-lifecycle.test.mjs` 写下 AC-01 至 AC-06 的测试。用验收编号命名测试，通过 `billing-tests` 记录实现前的失败。
2. 在 `src/billing/lifecycle.mjs` 实现建单和签发、作废。复用 `invoiceTotal`，验证 AC-01、AC-02、AC-05 和 AC-06。
3. 在同一模块实现精确金额校验、付款写入和已付款后的回调重试，验证 AC-03 至 AC-06。用相同的 `billing-tests` 检查 ID 记录通过结果。
4. 由独立评审者对照规格检查状态转换、金额和重试路径。按 Strict SDD 登记评审记录和 `independent-review` 结果，修复阻断验收或违反规则的问题后复审。

## 最终验证

- 在最终代码上执行注册检查 `billing-tests`（`npm test`）和 `no-console`，另记录项目的 `npm run lint`。
- 核对六项验收标准的测试及其记录，使用 Nexum Core 生成任务交接结果。

## 评审

- 按团队 `billing-change` 技能与 `billing` Policy 评审。Strict SDD 要求评审者独立于代码作者。
