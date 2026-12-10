# 账单支持 SAVE10 折扣码

> Task `20261208-invoice-discount` · profile `strict`

## 目标 (Goal)

调用 `invoiceTotal(lines, 'SAVE10')` 时，按整单小计减免 10%。保留不传折扣码时的原有行为。

## 范围 (Scope)

- `src/billing/invoice.mjs` 增加可选参数 `code`、折扣计算和无效码错误。
- `test/invoice.test.mjs` 新增按验收标准命名的 Node 测试。

## 非目标 (Non-goals)

- 不增加其他折扣码、到期配置、叠加折扣、API 路由或持久化。不改变原有账单行输入约定，不处理退款或贷项。

## 现状 (Current State)

- `src/billing/invoice.mjs:1` 只接收 `lines`，第 2 行直接累加 `qty * unitCents`。仓库内无其他调用方或折扣组件。
- `package.json:5` 用 Node 测试运行器执行 `test/*.test.mjs`，`test/todos.test.mjs:1` 已使用 `node:test` 和严格断言。
- 账单受 `billing-strict` 约束。适用标准为 `acme:billing/money` 和 `acme:testing/ac-naming`。

## 验收标准 (Acceptance Criteria)

- AC-01: 有多条账单行且码为 `SAVE10` 时，按整单小计减免 10%，返回整数分。
- AC-02: 码匹配忽略首尾空白和大小写，`' save10 '` 与 `SAVE10` 等价。
- AC-03: 折扣额恰好落在半分时向上舍入，且只对整单舍入一次。例如 2 分与 3 分两行的小计为 5 分，打折后为 4 分。
- AC-04: 不传 `code` 或显式传 `undefined` 时，返回原有小计。
- AC-05: 传入未知码、空白字符串或非字符串时抛出带 `code === 'INVALID_DISCOUNT'` 的错误，不修改账单行，使用原账单不传码重算仍为原小计。
- AC-06: 折扣最多抵扣整单小计。折扣大于小计时应付为 0，使用 `SAVE10` 的零元账单也应付 0。

## 设计与决策 (Design & Decisions)

- 沿用 `invoiceTotal` 返回整数分的接口。不传码继续复用原小计计算。已传值必须为字符串，去除首尾空白并转大写后只接受 `SAVE10`。无效码抛出 `Error`，其 `code` 为 `INVALID_DISCOUNT`，不返回一个看似成功的金额。
- 金额标准的原句为 “Compute a percentage of an amount as `Math.round(amountCents * bps / 10000)` — exactly one rounding (half up), applied to the invoice subtotal, never per line.” 以 `1000` 基点计算折扣分，再将折扣分限制在小计内，最后从小计扣减。计算以现有的非负整数分账单为范围。
- 将最后一步放在同模块标记为 `@internal` 的纯函数 `applyDiscountCents(subtotalCents, discountCents)`。测试直接调用此函数覆盖超额折扣，因为唯一的固定码 `SAVE10` 不会对合法小计产生超额折扣。生产路径复用同一函数，不引入可配置费率或测试码。

| # | 决策 | 备选 | 理由 |
|---|---|---|---|
| D-1 | 固定码单分支 | 通用码表加到期配置 | 仅有一个码，不引入未要求的配置和状态。 |
| D-2 | 对整单折扣额舍入一次 | 逐行舍入或直接给应付额乘 0.9 | 备选会在半分时产生差异，也不符合金额标准。 |
| D-3 | 无效码抛出带标识的错误 | 静默返回原价或改变返回类型 | 显式拒绝无效码，同时保证成功路径继续返回整数分。 |

## 风险与回退 (Risks & Rollback)

- 受影响的是显式传折扣码后计算的账单。舍入偏差或无效码被静默忽略会导致错价，用半分案例、未知码和无参回归测试拦截。
- 无持久化、并发写入、外部调用或权限变化。函数是纯计算，相同输入重试得到相同结果。回退时撤销实现与测试提交即可恢复原行为，本改动无需数据回滚。

## 验证方式 (Verification)

- AC-01: cmd:test, test:AC-01_SAVE10_discounts_the_invoice_subtotal
- AC-02: cmd:test, test:AC-02_SAVE10_ignores_whitespace_and_case
- AC-03: cmd:test, test:AC-03_rounds_a_half_cent_up_once, test:AC-03_preserves_cent_precision_on_a_large_subtotal
- AC-04: cmd:test, test:AC-04_preserves_subtotal_when_code_is_omitted
- AC-05: cmd:test, test:AC-05_rejects_invalid_codes_without_changing_subtotal
- AC-06: cmd:test, test:AC-06_caps_oversized_discount_at_subtotal, test:AC-06_keeps_a_zero_subtotal_at_zero

## 开放问题 (Open Questions)

- 无阻塞问题。折扣码规范化、错误格式和金额边界按上述标准执行。
