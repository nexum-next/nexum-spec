# Review · 账单支持 10% 折扣码

Verdict: pass

- Reviewer: `billing_review`（独立只读审查）
- Candidate: `d20b81e47690cc46490851f6614a538725603845` + dirty，工作树摘要 `sha256:bf3871882162d6500818541c1dcdce767af63cf2b4db6c998cda3c4e57c2d44a`

## 规格符合性 (Spec Compliance)

| 验收 | 实现 | 测试证据 |
|---|---|---|
| AC-01 | `src/billing/invoice.mjs:1,10,13-16` | `test/invoice.test.mjs:5-11` 验证 1000 分折至 900 分和大额精度 |
| AC-02 | `src/billing/invoice.mjs:10,14-16` | `test/invoice.test.mjs:13-16` 验证 2 分和 3 分汇总后，半分折扣只进位一次 |
| AC-03 | `src/billing/invoice.mjs:15-16` | `test/invoice.test.mjs:18-26` 验证折扣超过小计仍返回 0，空账单亦返回 0 |
| AC-04 | `src/billing/invoice.mjs:4-8` | `test/invoice.test.mjs:28-34` 验证无效码报错，冻结的输入可继续按原价计算 |
| AC-05 | `src/billing/invoice.mjs:3,10-11` | `test/invoice.test.mjs:36-41` 验证省略、显式传入 `undefined` 及空账单 |

## 代码质量 (Code Quality)

- 10% 以 1000 个基点表示。对固定比率先约分，避免大额整数的小计在乘法中间结果丢失精度，仍按整张账单只舍入一次。
- 超额测试模拟舍入值，实际断言生产函数返回的总额。测试结束会恢复模拟，且测试名称与 AC 映射一致。
- 只改动声明的发票函数和测试。未改动 HTTP、数据或持久状态，未发现密钥。审查运行 `npm test`（7 项通过）、`npm run lint` 和 `node --check src/billing/invoice.mjs`（均退出码 0）。

## 发现 (Findings)

无。
