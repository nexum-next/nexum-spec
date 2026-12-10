# Plan · 账单支持 SAVE10 折扣码

## 步骤 (Steps)

- [x] S1 (AC-01, AC-02, AC-03, AC-04, AC-05): 保留原小计路径，加入固定折扣码。
  - 改动：先在 `test/invoice.test.mjs` 写测试并确认新行为失败、原有行为通过，再在 `src/billing/invoice.mjs` 实现可选码、规范化、错误和整单舍入。
  - 测试：`AC-01_SAVE10_discounts_the_invoice_subtotal`、`AC-02_SAVE10_ignores_whitespace_and_case`、`AC-03_rounds_a_half_cent_up_once`、`AC-03_preserves_cent_precision_on_a_large_subtotal`、`AC-04_preserves_subtotal_when_code_is_omitted`、`AC-05_rejects_invalid_codes_without_changing_subtotal`。
  - 验证：cmd:test
- [x] S2 (AC-06): 将封顶逻辑放进同文件的内部金额函数，验证超额折扣和零元账单。
  - 改动：先增补测试，再加入并接入 `applyDiscountCents`。测试仅在单元层构造超额折扣，不增加生产码。
  - 测试：`AC-06_caps_oversized_discount_at_subtotal`、`AC-06_keeps_a_zero_subtotal_at_zero`。
  - 验证：cmd:test
- [x] S3 (AC-01–AC-06): 独立评审实际改动，执行 Nexum 验证并保存 evidence。
  - 改动：只记录任务评审及验证证据。核对审批状态、实际变更范围和每条 AC。
  - 验证：cmd:lint、cmd:test、cmd:no-console。额外执行 `node --check src/billing/invoice.mjs`，因为当前 lint 未包含该文件。

## 回退点 (Rollback Points)

- S1–S2 可整组回退。撤销账单实现及新增测试的改动即可恢复原行为，不涉及数据处理。
- S3 验证未通过则保留任务未完成状态，修复后重新评审和验证。
