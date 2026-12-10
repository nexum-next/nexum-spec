# 账单支持 10% 折扣码

> Strict 任务 `20261208-10`。以下折扣规则为待批准方案。

## 目标 (Goal)

账单调用方可传入一个折扣码，将符合条件的账单应付金额减少 10%，同时保留现有调用行为。

## 范围 (Scope)

- `src/billing/invoice.mjs` 为 `invoiceTotal(lines, discountCode?)` 增加可选的第二个位置参数，继续返回以分计的 `number`。
- `test/invoice.test.mjs` 使用现有 Node 测试框架验证折扣、原接口行为和取整边界。

## 非目标 (Non-goals)

- 不新增 HTTP 接口、前端、数据存储、依赖或折扣码管理。暂不支持多个码、叠加、有效期或使用次数。
- 不重写行项目汇总逻辑，不新增行项目校验，也不改变负小计的账单金额。

## 现状 (Current State)

- `src/billing/invoice.mjs:1-3` 导出 `invoiceTotal(lines)`，按 `qty * unitCents` 汇总，无折扣参数。
- `package.json:5-7` 已用 `node --test test/*.test.mjs` 发现顶层测试文件，现有 lint 不直接检查账单模块。
- `test/todos.test.mjs:1-2,30` 使用 `node:test` 和 `node:assert/strict`，用 AC 编号标注测试。
- `.nexum/project.yaml:13-20` 规定 lint 与 test 为必跑验证项；项目未索引适用标准。

## 验收标准 (Acceptance Criteria)

- AC-01: 小计为正的安全整数分且传入精确匹配的 `SAVE10` 时，以整单小计的 90% 计算应付；例如两行合计 1000 分，应付 900 分。
- AC-02: 不传码或传入 `undefined` 时，原有汇总行为不变。
- AC-03: 未知码、空字符串、大小写或空白不同的码，以及非字符串值，均不触发折扣且不新增折扣码错误。
- AC-04: 折后应付金额只在整单汇总后取整一次，恰好半分时向上取整。例如 104、105、106 分分别应付 94、95、95 分，两条各 6 分的账单行应付 11 分。在安全整数上界附近也按同样规则，不多算或少算一分。
- AC-05: 即使传入 `SAVE10`，空账单、零或负小计，以及不属于安全整数分的小计，都返回原汇总结果。

## 设计与决策 (Design & Decisions)

| # | 待批准决策 | 备选 | 取舍 |
|---|---|---|---|
| D-1 | 可选第二参数使用固定码 `SAVE10`，精确匹配 | options 对象或配置化码表 | 当前只有一个码，不引入新对象结构或配置；将来支持多码可单独设计。 |
| D-2 | 不匹配则保持原价，不抛折扣码错误 | 抛错阻止账单计算；忽略大小写和空白 | 保持总额函数的旧调用方式，不把近似输入认作有效码；若调用方需要显示码是否有效，另设接口。 |
| D-3 | 对正的安全整数分小计计算 90%，取整一次，半分进位 | 先舍入折扣额再相减；逐行舍入 | 以最终应付金额为准，避免逐行取整累积误差。折扣计算使用精确的整数运算，避免浮点乘法错一分。 |

- 现有小计计算先完成，折扣只对可精确表示的小计生效，不改动账单行或保存任何状态。重复计算不会叠加折扣。没有数据库、权限、并发写入或迁移改动。

## 风险与回退 (Risks & Rollback)

- 主要风险是额外输入意外触发折扣或金额差一分。用精确匹配、边界金额和原接口回归用例覆盖。
- 出现计算回归时回退本任务在账单模块和对应测试文件的改动即可恢复旧行为，无需迁移数据。

## 验证方式 (Verification)

- AC-01: cmd:test, test:AC-01 SAVE10 discounts the full subtotal
- AC-02: cmd:test, test:AC-02 omitted code preserves the subtotal
- AC-03: cmd:test, test:AC-03 nonmatching codes preserve the subtotal
- AC-04: cmd:test, test:AC-04 rounds the discounted subtotal once to whole cents
- AC-05: cmd:test, test:AC-05 preserves noneligible subtotals

## 开放问题 (Open Questions)

- 无阻塞问题。码值、匹配及金额规则均作为本方案的一部分提交审批。
