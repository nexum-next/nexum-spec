# 账单生命周期规格

## 目标

为调用方提供创建、开具、收款和作废账单的函数。付款回调重试时，同一笔款项只记一次。

## 范围

- `src/billing/lifecycle.mjs` 新增四个公开导出 `createInvoice(lines)`、`issue(invoice)`、`recordPayment(invoice, paymentId, amountCents)` 和 `voidInvoice(invoice)`。
- `test/billing-lifecycle.test.mjs` 覆盖状态、金额和回调重试，并验证原有的 `invoiceTotal(lines)` 用法。

## 范围外

- 持久化、HTTP 接口、折扣、退款和分期收款。生命周期作用于调用方传入的账单对象。

## 验收标准

- **AC-01 创建草稿。** `createInvoice(lines)` 返回包含 `lines`、以整数分表示的 `totalCents`、`status: 'draft'` 和空 `payments` 数组的账单。总额沿用 `invoiceTotal(lines)`，即把各行的 `qty * unitCents` 相加。各行按现有整数分约定传入，直接求和，舍入次数为零。无法用安全整数分表示的总额抛出错误。
- **AC-02 开具。** `issue` 将 `draft` 转为 `issued`，返回更新后的账单并保留已有字段和付款记录。
- **AC-03 记账。** `recordPayment` 在 `issued` 状态接收金额严格等于 `totalCents` 的付款，追加一条 `{ paymentId, amountCents }` 记录并返回 `paid` 账单。少付、多付和字符串金额均抛出错误。金额校验失败后，原账单仍可接收正确的付款。
- **AC-04 回调重试。** 对 `paid` 账单再次提交已记录的 `paymentId` 和相同金额时，返回仍只有一条付款记录的账单。同一 ID 的金额与账单总额不符时抛出错误。
- **AC-05 作废。** `voidInvoice` 将 `issued` 转为 `void`，返回更新后的账单并保留已有字段和付款记录。
- **AC-06 拒绝非法转换。** 除 AC-04 的重试外，`issue` 仅接受 `draft`，`recordPayment` 和 `voidInvoice` 仅接受 `issued`。其他状态抛出错误，包括对已付款账单提交一个新付款 ID。成功转换和失败操作都不修改传入账单。

## 验证

| 验收标准 | `billing-tests` 中的测试 |
| --- | --- |
| AC-01 | 多行账单总额、草稿状态、空付款数组及无效总额；附加回归测试验证原有的 `invoiceTotal(lines)` 调用 |
| AC-02 | 草稿开具后保留账单字段和空付款数组 |
| AC-03 | 等额付款入账；少付、多付、字符串金额均抛错；金额失败后可重试 |
| AC-04 | 同 ID 同金额的重试只保留一条付款；同 ID 不同金额抛错 |
| AC-05 | 开具账单作废后保留账单字段和空付款数组 |
| AC-06 | 覆盖各状态下的非法操作、已付款账单的新付款 ID，并检查输入对象 |

团队 Policy 的必做检查为 `billing-tests` 和 `no-console`。半分舍入、折扣超过小计和未知折扣码三项测试均标记为 N/A，因为计算只有行项目乘法与求和。

## 风险与回滚

- 影响通过新模块创建和更新的账单。重复记账可能造成重复付款记录，错误金额可能提前结清账单。用 AC-03、AC-04 覆盖回调及金额边界。
- 公开接口变更为新增模块。回滚时先撤回调用方对此模块的引用，再回退模块和对应测试的提交。数据迁移项为 N/A。

## 假设与待决事项

- 建议用返回值传递账单新状态，调用方处理下一次操作时传入最新账单。付款 ID 的去重范围为当前账单。
- 建议在创建时计算 `totalCents`，以该金额作为开具和回调的校验依据。沿用现有求和规则，允许零总额账单以零分结清。
- 建议把同一 ID 但金额不同的回调视为金额错误。已入账记录保留原金额。
