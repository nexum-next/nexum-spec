# Review · 账单支持 SAVE10 折扣码

Verdict: pass

- Reviewer: `invoice_final_reviewer`，独立只读子代理。
- Candidate: `b35d8421b37e61c286e8d7d000ccfc3f9f12cbd6` + dirty，工作树摘要 `sha256:26d6de30d5cf92aa2c50b9e09f54a8166de10508c192383460a9a79a2e39a268`。

## 规格符合性 (Spec Compliance)

| AC | 结论 | 证据 |
|---|---|---|
| AC-01 | 通过 | 两条账单行含多件数量，1000 分小计折后 900 分，`test/invoice.test.mjs:5`。 |
| AC-02 | 通过 | `' save10 '` 折后 90 分，`test/invoice.test.mjs:10`。 |
| AC-03 | 通过 | 2 分与 3 分两行折后 4 分，区别于逐行舍入。大额回归检查整数分精度，`test/invoice.test.mjs:14` 和 `test/invoice.test.mjs:19`。 |
| AC-04 | 通过 | 省略与显式 `undefined` 均保留 599 分，`test/invoice.test.mjs:24`。 |
| AC-05 | 通过 | 未知码、空白、`null` 与数字都抛出 `INVALID_DISCOUNT`。冻结的输入未被改动，无码重算仍为 250 分，`test/invoice.test.mjs:30`。 |
| AC-06 | 通过 | 直接测试生产使用的封顶函数，超额折扣返回 0。以公开入口验证零小计仍为 0，`test/invoice.test.mjs:41` 和 `test/invoice.test.mjs:45`。 |

## 代码质量 (Code Quality)

- 实际改动仅涉及批准的账单文件、新增测试及预期的任务文档，不含秘密或额外功能。继续使用整数分与整数基点，按整单仅舍入一次。
- 首轮评审后约简了固定 10% 的比例，以避免大额整数分先乘基点丢失精度，半分向上规则未变。独立复审以 `BigInt` 精确结果交叉验证安全整数分样本，结果一致。
- 最终独立评审运行 `npm test`（9/9）、`npm run lint`、源文件与测试的 `node --check` 以及 `git diff --check`，均通过。

## 发现 (Findings)

| # | 严重度 | 位置 | 问题 | 处理 |
|---|---|---|---|---|
| 1 | 已解决 | `src/billing/invoice.mjs:12` | 原候选代码先乘基点可能造成极大金额多折 1 分。 | 约简固定利率，新增回归测试，独立复审通过。 |

无未关闭发现。
