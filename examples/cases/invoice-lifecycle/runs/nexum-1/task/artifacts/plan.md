# 账单生命周期实施计划

1. 在 `test/billing-lifecycle.test.mjs` 中为 AC-01 至 AC-06 编写带验收编号的测试。每个用例独立加载新模块，使缺失实现时每个验收项都有可识别的失败记录。通过 Nexum 按 Policy 的注册 ID `billing-tests` 执行，保留失败记录。原有求和测试作为回归证据。
2. 在 `src/billing/lifecycle.mjs` 中实现 AC-01 至 AC-06。复用 `invoiceTotal`，按状态限制开具、收款和作废，校验付款金额，并在已付款状态识别同一 ID 的重试。通过相同的 `billing-tests` ID 记录测试通过。
3. 对照规格和计划独立审查这两个文件的最终差异。重点核对失败后是否保留原状态、回调重试是否重复记账、已付款账单是否会接受新付款 ID。将结论登记在同任务的 `artifacts/review.md`，并以 `independent-review` 记录评审结果。

## 最终验证

- 通过 Policy 注册的 `billing-tests` 和 `no-console` 执行最终检查。
- 执行 `npm run lint`。现有 lint 只覆盖服务和待办模块，再用 `node --check src/billing/lifecycle.mjs` 检查新增模块。
- 按验收编号汇总测试的失败与通过记录，核对 Nexum 输出中的验证结果和 Policy 状态。

## 评审

- 由未编写实现的评审代理或人员执行 Strict SDD 独立评审。依据 `billing-change`、整数分规则、规格和计划审查最终差异。
