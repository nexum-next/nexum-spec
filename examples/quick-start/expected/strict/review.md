# Review · 账单支持 10% 折扣码

Verdict: pass
- Reviewer: 独立只读评审子代理 `invoice_review`
- Candidate: `4a91c4c9199c069ecacf734a48835149213edc9f` + dirty（账单模块、新账单测试与任务文件）

## 规格符合性 (Spec Compliance)

| 验收标准 | 实现与测试证据 |
|---|---|
| AC-01 | `src/billing/invoice.mjs:2-8` 对精确匹配的码按小计计算。 `test/invoice.test.mjs:5-12` 验证两行共 1000 分折后 900 分，并且可在冻结的行项目上重复计算。 |
| AC-02 | `src/billing/invoice.mjs:2-4` 保留原小计。 `test/invoice.test.mjs:15-19` 覆盖省略参数、显式 `undefined` 和空账单。 |
| AC-03 | `src/billing/invoice.mjs:3-4` 严格匹配固定码。 `test/invoice.test.mjs:21-25` 覆盖未知码、空串、大小写、空白及可转为有效码字符串的数组等非字符串输入。 |
| AC-04 | `src/billing/invoice.mjs:2,8` 汇总后以整数运算取整一次。 `test/invoice.test.mjs:27-37` 覆盖半分附近、逐行舍入反例和安全整数上界附近的浮点误差反例。 |
| AC-05 | `src/billing/invoice.mjs:3-4` 保留不符合折扣条件的小计。 `test/invoice.test.mjs:39-44` 覆盖空账单、零、负数、小数和超出安全整数范围的值。 |

## 代码质量 (Code Quality)

- 原行项目汇总逻辑未变。折扣计算无状态，不修改输入，结果仍是 `number`。无新增依赖或范围外代码改动。
- 对正的安全整数分，整数除法计算 `floor((9 × 小计 + 5) / 10)`，返回值未超出安全整数范围。评审使用另一种商余算法交叉检查 2,000 个金额，包含安全整数最大值，结果一致。
- 评审独立运行 `npm test`（10 项通过）、`npm run lint`、账单模块语法检查和差异格式检查，全部通过。不修改工作树，在内存中以原账单模块运行同一组新测试，只有 AC-01 和 AC-04 按预期失败。

## 发现 (Findings)

无。
