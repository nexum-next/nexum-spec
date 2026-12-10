# Plan · 账单支持 SAVE10 折扣码

> 获得 Nexum 批准后开始。先写测试并确认新行为的断言按预期失败，再修改业务代码。

## 步骤 (Steps)

- [x] S1 (AC-01, AC-02, AC-05): 支持整单折扣及单次取整，保持旧调用兼容。
  - 改动: 在 `test/invoice.test.mjs` 写测试并记录红灯与旧行为通过结果，再修改 `src/billing/invoice.mjs`，按 1000 基点计算折扣并从小计扣除。
  - 测试: `AC-01 applies SAVE10 to the invoice subtotal`、`AC-02 rounds the invoice discount once at half a cent`、`AC-05 preserves totals when no code is supplied`。
  - 验证: cmd:test
  - TDD 结果: 实现前 AC-01（2500 ≠ 2250）和 AC-02（15 ≠ 13）如预期失败，AC-05 通过。实现后 4 项测试全部通过。
- [x] S2 (AC-03, AC-04): 明确拒绝无效码并给折扣封顶。
  - 改动: 先写无效码和超额折扣失败用例。超额用例在单个测试内模拟舍入结果并在测试结束时自动恢复，再补上严格匹配和折扣封顶。另测真实零小计。
  - 测试: `AC-03 rejects invalid codes without changing the invoice`、`AC-04 caps the discount at the subtotal`。
  - 验证: cmd:test，另运行 `node --check src/billing/invoice.mjs`。
  - TDD 结果: 实现前 AC-03（未抛异常）和 AC-04（-50 ≠ 0）如预期失败。实现后 6 项测试及账单模块语法检查通过。
- [x] S3 (AC-01, AC-02, AC-03, AC-04, AC-05): 独立审查与交付验证。
  - 改动: 按任务契约独立审查实际差异并记录到任务目录的 `review.md`，再用 Nexum 对最终差异执行验收追踪、项目检查和团队包检查。
  - 测试: 复查上述全部 AC 测试及其覆盖范围。
  - 验证: cmd:test、cmd:lint、cmd:no-console，由 Nexum 生成证据。

## 回退点 (Rollback Points)

- S1 或 S2 未验证通过时，撤回该步骤的代码和测试增量，保留此前已验证的状态。
- 发布后如需回退，先停用依赖折扣的新调用，再撤销本次业务代码和测试。无数据回迁。
