# 账单生命周期实现计划

1. 在 `test/lifecycle.test.mjs` 先写 AC-01 至 AC-05 的测试，用 AC 编号命名。通过 Nexum 运行 Policy 注册的 `billing-tests`，记录预期失败和原因。
2. 在 `src/billing/lifecycle.mjs` 复用 `invoiceTotal` 创建草稿，实现签发、作废与非法状态保护（AC-01、AC-02、AC-05）。实现全额付款与重复回调处理（AC-03、AC-04、AC-05）。
3. 用同一个 `billing-tests` 检查记录通过结果。依据规格和团队账单规则做独立评审。若评审发现阻断问题，修复后重新评审。

## 最终验证

- 通过 Nexum 运行 Policy 注册的 `billing-tests` 和 `no-console`，记录最终代码的结果。
- 运行 `npm run lint` 和 `node --check src/billing/lifecycle.mjs`。现有 lint 检查仅覆盖服务入口和待办模块。

## 评审

- 由独立评审者检查规格、计划和代码差异，重点核对整数金额比较、回调重试和非法状态转换。登记评审记录和结论。
