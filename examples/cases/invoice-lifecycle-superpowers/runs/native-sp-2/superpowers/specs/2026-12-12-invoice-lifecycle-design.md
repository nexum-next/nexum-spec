# 账单生命周期设计

2026-12-12 由 dev 批准。目标是让调用方开具账单、登记全额付款或作废已开具账单，并安全处理同一笔付款的重复回调。

## 接口与数据

新增 `src/billing/lifecycle.mjs`。账单包含 `lines`、`totalCents`、`status` 和 `payments`。付款记录为 `{ paymentId, amountCents }`。调用方保存每次操作返回的账单，并在处理下一次操作时传入最新账单。

采用独立模块，复用 `invoiceTotal(lines)` 按 `qty * unitCents` 求和。直接状态检查适用于这三个转换。通用状态机或持久化服务需要额外的数据结构和调用约定。

## 验收标准

| 验收项 | 行为 |
| --- | --- |
| AC-01 创建 | `createInvoice(lines)` 保留账单行快照，保存整数分总额，返回 `draft` 账单和空 `payments`。行数量、单价和总额使用非负安全整数。 |
| AC-02 开具 | `issue(invoice)` 将 `draft` 转为 `issued`，返回更新后的账单。 |
| AC-03 付款 | `recordPayment(invoice, paymentId, amountCents)` 在 `issued` 状态登记一笔与总额严格相等的付款，转为 `paid`。金额不符时抛错。零金额账单也按全额规则处理。 |
| AC-04 重复回调 | 同一账单在 `paid` 状态收到已记录的付款 ID 时，以该笔付款记录的 `amountCents` 校验回调。金额相同则返回当前账单，金额不符则抛错。 |
| AC-05 作废 | `voidInvoice(invoice)` 将 `issued` 转为 `void`，返回更新后的账单。 |
| AC-06 非法转换 | 其余状态转换抛错，包括对 `paid` 账单使用新付款 ID。状态操作保留传入对象。 |

## 金额规则

账单金额以整数分计算。团队规定百分比计算使用 `Math.round(amountCents * bps / 10000)`，在账单小计上只舍入一次，采用半入舍入。本次账单按数量和单价直接求和。半分舍入、折扣封顶、未知折扣码 `INVALID_DISCOUNT` 和新增可选参数的回归用例均不适用。

## 风险与回滚

影响范围是通过新模块创建的内存账单。付款去重依赖同一账单的最新状态，调用方负责串行提交对同一账单的更新。回滚时撤销新模块及其测试，无需数据迁移。
