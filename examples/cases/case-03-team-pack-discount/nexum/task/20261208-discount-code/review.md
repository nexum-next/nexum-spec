# Review · 账单支持 SAVE10 折扣码

Verdict: pass

- Reviewer: `nexum_reviewer`，独立只读复审
- Candidate: `17d0f3cf58483a9734081ff864bffc1d62c2cbc9` + dirty，`sha256:62c90d499c661c3acb8d5d4dff6615a0f477a91473365e71969d663dbc9bffcd`

## 规格符合性 (Spec Compliance)

| AC | 审查证据 |
|---|---|
| AC-01 | `test/invoice.test.mjs:5` 证实按两行整单小计打折，2500 分变为 2250 分。 |
| AC-02 | `test/invoice.test.mjs:10` 证实以整单 15 分计算并只取整一次，折扣 2 分，实付 13 分。 |
| AC-03 | `test/invoice.test.mjs:15` 覆盖未识别或非精确匹配的码，断言错误码为 `INVALID_DISCOUNT`，行项及小计不变。 |
| AC-04 | `test/invoice.test.mjs:24` 覆盖真实空单和受控超额折扣，均返回 0 分。 |
| AC-05 | `test/invoice.test.mjs:32` 覆盖不传码、显式 `undefined` 和空单，金额保持原行为。 |

## 代码质量 (Code Quality)

折扣使用整数基点及 Acme 规定的取整顺序，取整仅一次且封顶为小计。未新增其他折扣码、写入状态、变更接口以外的行为或引入密钥。复审运行了目标文件的 5 项测试、账单模块语法检查及 `git diff --check`，均通过。

## 发现 (Findings)

| # | 严重度 | 位置 | 问题 | 处理 |
|---|---|---|---|---|
| 1 | 原阻塞项，已解决 | `src/billing/invoice.mjs:14` | 初审发现运算顺序偏离已批准的金额标准。 | 恢复先乘基点再除以 10000 的标准顺序，并移除断言不同算法的额外用例。复审通过。 |
| 2 | 非阻塞 | `src/billing/invoice.mjs:14` | 标准公式在接近 JavaScript 安全整数上限的极大账单小计上可能产生一分误差。 | 本任务沿用已批准标准。若需支持该数量级，应单独定义金额范围或修订金额标准。 |
