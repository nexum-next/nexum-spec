# 账单支持 10% 折扣码

> Task `20261208-10` · profile `strict` · 本文件是任务契约，契约章节变更后须重新审批。

## 目标 (Goal)

为发票总额计算增加一个 10% 折扣码，并保持不使用折扣码的调用兼容。

## 范围 (Scope)

- `src/billing/invoice.mjs` 的 `invoiceTotal` 新增可选的第二个参数 `discountCode`。
- `test/invoice.test.mjs` 增加发票单元测试。

## 非目标 (Non-goals)

- 不修改 HTTP 接口、存储、行项目结构或原有行项目校验行为。
- 不支持折扣叠加、其他折扣码、有效期、发放、核销或历史账单重算。

## 现状 (Current State)

- `src/billing/invoice.mjs:1` 导出 `invoiceTotal(lines)`，第 2 行累加 `qty * unitCents`。函数无副作用，只返回金额。
- `test/todos.test.mjs:1` 使用 `node:test` 和严格断言。`package.json:6` 的 `npm test` 会自动发现新账单测试，第 7 行的 lint 未覆盖账单文件。

## 验收标准 (Acceptance Criteria)

- AC-01: 传入 `SAVE10` 时，从整张发票的小计扣除 10%，仍返回整数分。小计为 1000 分时返回 900 分。
- AC-02: 折扣恰好为半分时，在汇总后只舍入一次并向上取整。两行分别为 2 分和 3 分时，折扣为 1 分，总额为 4 分。
- AC-03: 折扣计算结果达到或超过小计时，折后总额为 0，不为负。空账单使用 `SAVE10` 也返回 0。
- AC-04: 提供除 `SAVE10` 外的值时（不含 `undefined`），抛出 `code === 'INVALID_DISCOUNT'` 的错误。不修改输入，同一账单仍可按原价计算。
- AC-05: 省略折扣码或显式传入 `undefined` 时，继续返回原有小计，含空账单。

## 设计与决策 (Design & Decisions)

采用 `acme:billing/money` 和 `acme:testing/ac-naming`。保留原有行项目求和。合法码按精确字符串匹配，区分大小写，不裁剪空白。无折扣只指省略或 `undefined`。

金额以整数分表示，10% 表示为 1000 个基点。团队标准的确切舍入规则是 “Compute a percentage of an amount as `Math.round(amountCents * bps / 10000)` — exactly one rounding, half away from zero, applied to the invoice subtotal, never per line.” 对非负发票小计，用 `Math.min(subtotalCents, Math.round(subtotalCents * bps / 10000))` 限制折扣，再从小计扣除。不改变现有金额类型和行项目输入契约。

| # | 决策 | 备选 | 理由 |
|---|---|---|---|
| D-1 | `invoiceTotal(lines, discountCode?)` 接收固定的 `SAVE10` | 第二参数为选项对象，或新增单独计算函数 | 只需传一个码，旧签名和整数返回值不变。不提前引入多种折扣配置。 |
| D-2 | 拒绝无效码，错误通过 `code` 暴露 | 静默按原价返回，或改为返回结果对象 | 便于调用方区分失败，不静默忽略折扣请求，不改变成功调用的返回类型。 |
| D-3 | 汇总后按基点舍入一次并封顶 | 逐行舍入，或把小计直接乘以 0.9 | 避免一分钱误差，并明确折后总额下界。 |

固定的 10% 在正常非负小计上不会超过小计。封顶测试会隔离模拟一次过大的折扣计算结果，以覆盖防护，不增加可用折扣码或生产接口。

## 风险与回退 (Risks & Rollback)

- 只影响更新后调用本函数并传入折扣码的发票。旧调用、已存账单和外部接口不变。
- 主要风险是舍入顺序错配、无效码被静默忽略或旧调用回归。用半分、超额、无效码和无折扣测试分别检测。
- 这是无副作用的同步计算，无重试、并发状态、权限变更或数据迁移。回退本次代码与测试改动即可恢复原实现，无数据回填。

## 验证方式 (Verification)

- AC-01: cmd:test, test:AC-01 applies SAVE10 to the subtotal
- AC-02: cmd:test, test:AC-02 rounds half a cent once after summing
- AC-03: cmd:test, test:AC-03 caps an oversized discount, test:AC-03 keeps an empty invoice at zero
- AC-04: cmd:test, test:AC-04 rejects invalid codes without changing the invoice
- AC-05: cmd:test, test:AC-05 preserves totals when the code is omitted

## 开放问题 (Open Questions)

- 无阻塞问题。`SAVE10` 为拟定码，以这版契约的审批结果为准。
