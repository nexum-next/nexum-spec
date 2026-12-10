# Plan · 账单支持 10% 折扣码

> 仅在 Nexum Spec 记录有效批准后开始。每步关联验收标准，先测后改。

## 步骤 (Steps)

- [x] S1 (AC-01, AC-02, AC-05) 保留原价调用，支持按小计计算 `SAVE10`
  - 改动：先在 `test/invoice.test.mjs` 添加 AC-01 和 AC-02 并确认未实现时失败，同时添加 AC-05 作为兼容性基线。再为 `src/billing/invoice.mjs` 增加可选参数和按基点舍入逻辑。
  - 测试：`AC-01 applies SAVE10 to the subtotal`、`AC-02 rounds half a cent once after summing`、`AC-05 preserves totals when the code is omitted`。
  - 精度回归：AC-01 增加接近 JavaScript 安全整数上限的小计。按等价的基点除数计算，避免中间乘积损失整数精度，仍只舍入一次。
  - 验证：`node --test test/invoice.test.mjs`，完成后运行 `cmd:test`。
- [x] S2 (AC-03, AC-04) 封顶折扣并明确拒绝无效码
  - 改动：先写超额折扣和无效码测试，确认失败，并加空账单边界测试。封顶用当前测试上下文临时模拟过大的舍入结果，测试结束自动恢复。再在生产函数里实现封顶和稳定错误码。
  - 测试：`AC-03 caps an oversized discount`、`AC-03 keeps an empty invoice at zero`、`AC-04 rejects invalid codes without changing the invoice`。
  - 验证：`node --test test/invoice.test.mjs`，完成后运行 `cmd:test`。
- [x] S3 (AC-01, AC-02, AC-03, AC-04, AC-05) 汇总交付证据
  - 改动：无业务改动。对照 spec 独立审查，再用 Nexum 验证并记录结果。
  - 验证：`node --check src/billing/invoice.mjs`、`cmd:lint`、`cmd:test` 和全部 AC 映射。

## 回退点 (Rollback Points)

- S1 或 S2 后若改动有回归，同步撤回该步的函数和测试改动。如果撤回 S2，不单独交付 S1，因为它还未实现无效码约定。
- 发布后可整体撤回发票函数和新增测试，无需数据迁移或补偿。
