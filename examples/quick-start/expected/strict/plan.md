# Plan · 账单支持 10% 折扣码

> Strict 任务 `20261208-10`。业务代码和测试待用户明确批准后改动。

## 步骤 (Steps)

- [x] S1 (AC-01, AC-02, AC-03, AC-04, AC-05): 先写折扣及边界测试，再实现并验证账单折扣。
  - 改动: 新增 `test/invoice.test.mjs`，扩展 `src/billing/invoice.mjs` 的 `invoiceTotal`；保持其他模块不变。
  - 测试: 先添加 `AC-01 SAVE10 discounts the full subtotal`、`AC-02 omitted code preserves the subtotal`、`AC-03 nonmatching codes preserve the subtotal`、`AC-04 rounds the discounted subtotal once to whole cents`、`AC-05 preserves noneligible subtotals`。先运行 `node --test test/invoice.test.mjs`，确认 AC-01、AC-04 因缺少折扣而失败，原行为测试通过。再实现条件分支和精确整数分取整，重跑至全部通过。
  - 验证: cmd:test、cmd:lint，以及 `node --check src/billing/invoice.mjs`。提交独立只读评审后运行 `nexum verify` 记录验收证据。
  - TDD 记录: 实现前账单测试 3 通过、2 失败（AC-01 实得 1000、预期 900，AC-04 实得 104、预期 94）。实现后项目测试 10 项通过，lint 与账单模块语法检查通过。

## 回退点 (Rollback Points)

- S1 后如需回退，只撤销本任务对账单模块和新测试文件的改动，重跑项目 lint 与 test。
