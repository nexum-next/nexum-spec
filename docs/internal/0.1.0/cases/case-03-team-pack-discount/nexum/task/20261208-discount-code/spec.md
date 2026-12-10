# 账单支持 SAVE10 折扣码

> Task `20261208-discount-code` · profile `strict`

## 目标 (Goal)

让 `invoiceTotal(lines, code)` 接受可选折扣码。`SAVE10` 对整单小计减免 10%，旧调用继续得到原有的整数分金额。

## 范围 (Scope)

- `src/billing/invoice.mjs`：在现有整单小计之上实现 `SAVE10`，保留返回整数分的签名。
- `test/invoice.test.mjs`：覆盖整单折扣、取整、无效码、折扣封顶和旧调用兼容性。

## 非目标 (Non-goals)

- 不新增其他折扣码、叠加折扣、折扣码配置或有效期管理。
- 不改行项格式、退款与贷项规则、HTTP 接口或持久化数据。

## 现状 (Current State)

- `src/billing/invoice.mjs:1` 仅接受 `lines`。`src/billing/invoice.mjs:2` 以 `qty * unitCents` 求和直接返回金额，仓库内暂无其他调用方。
- `test/todos.test.mjs:1-2` 使用 `node:test` 和严格断言。`package.json:6` 会执行新增的账单测试。`package.json:7` 的现有 lint 不覆盖账单模块，计划另做语法检查。

## 验收标准 (Acceptance Criteria)

- AC-01: 传入精确匹配的 `SAVE10` 时，按整单小计减免 10%。例如两行小计合计 2500 分，返回 2250 分。
- AC-02: 整单折扣额恰为半分时向上取整，且整单只取整一次。例如两行分别为 11 分和 4 分时，整单折扣额为 2 分（逐行取整只会减 1 分），返回 13 分。
- AC-03: 传入非 `undefined` 且不是 `SAVE10` 的值时，抛出 `code === 'INVALID_DISCOUNT'` 的错误，不返回折后金额，不修改原账单行项和小计。
- AC-04: 计算出的折扣大于小计时，折扣封顶为小计，应付金额为 0 分。
- AC-05: 省略 `code` 或显式传入 `undefined` 时，金额与旧调用完全一致，包括空账单返回 0 分。

## 设计与决策 (Design & Decisions)

| # | 决策 | 备选 | 理由 |
|---|---|---|---|
| D-1 | 保留原有行项求和，以整数分表示小计，使用 1000 基点计算整单折扣。折扣取整后以小计封顶，再从小计减去折扣。 | 逐行取整、直接把小计乘 0.9 后取整 | 与金额标准一致，避免半分时产生一分差异。 |
| D-2 | 仅接受完全匹配的 `SAVE10`。缺参和 `undefined` 走原有路径，其余值抛出带 `INVALID_DISCOUNT` 的错误。 | 大小写归一、默默忽略未知码 | 保持旧调用和数字返回类型，让无效折扣明确可见。 |
| D-3 | 只保留现有业务入口。封顶测试受控模拟一次超过小计的舍入结果，并补测真实零小计。 | 为测试导出折扣助手，或新增一个超额折扣码 | 合法非负小计下，唯一的 10% 折扣不可能自然超过小计。受控测试能覆盖防线而不新增业务接口。 |

`acme:billing/money` 的原文取整规则：

> Compute a percentage of an amount as `Math.round(amountCents * bps / 10000)` — exactly one rounding (half up), applied to the invoice subtotal, never per line. Amounts in this calculation are never negative; refunds and credits are separate documents.

折扣金额以 `Math.min(subtotalCents, roundedDiscountCents)` 封顶。折扣路径使用标准约定的非负金额，未传码的旧路径不引入新的行项校验。计算不读写外部状态，不涉及部分提交、重试或并发控制。`acme:testing/ac-naming` 要求按 AC 编号命名测试。

## 风险与回退 (Risks & Rollback)

- 仅影响传入折扣码的新调用。取整对象错误可能造成一分差异，见 AC-02。未知码被误用或旧调用改变，见 AC-03 和 AC-05。
- 无迁移或持久化写入。回退本次业务代码与测试变更即可恢复原行为。若已有新调用方依赖折扣，先停用其传码，避免回退后静默失去折扣。

## 验证方式 (Verification)

- AC-01: cmd:test, test:AC-01 applies SAVE10 to the invoice subtotal
- AC-02: cmd:test, test:AC-02 rounds the invoice discount once at half a cent
- AC-03: cmd:test, test:AC-03 rejects invalid codes without changing the invoice
- AC-04: cmd:test, test:AC-04 caps the discount at the subtotal
- AC-05: cmd:test, test:AC-05 preserves totals when no code is supplied

## 开放问题 (Open Questions)

- 无阻塞性问题。按上述设计提请批准。
