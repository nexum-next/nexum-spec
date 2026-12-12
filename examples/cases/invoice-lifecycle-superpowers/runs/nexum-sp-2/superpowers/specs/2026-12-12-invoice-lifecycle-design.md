# 账单生命周期

## 目标与范围

新增 `src/billing/lifecycle.mjs`，导出 `createInvoice(lines)`、`issue(invoice)`、`recordPayment(invoice, paymentId, amountCents)` 和 `voidInvoice(invoice)`。账单从 `draft` 签发为 `issued`，再经一次全额付款成为 `paid`，也可从 `issued` 作废为 `void`。新增接口处理调用方传入的账单对象，范围限于模块和测试。

## 实现方案

沿用现有 ES 模块和 `invoiceTotal(lines)`。用四个函数表达各自允许的状态转换。新增账单对象包含 `lines`、`totalCents`、`status` 和 `payments`。创建时复制账单行并计算总额，签发、付款和作废返回更新后的对象，原账单可用于比较操作前后的状态。

`createInvoice` 以整数数量和整数分单价创建 `draft`，初始化空支付数组。行金额和账单总额须处在 JavaScript 的安全整数范围内，账单总额须为非负整数分。`issue` 只接受 `draft`，`voidInvoice` 只接受 `issued`。

`recordPayment` 要求 `amountCents` 严格等于账单总额。对 `issued` 接收一次付款，加入 `{ paymentId, amountCents }` 并返回 `paid`。对 `paid`，同一个 `paymentId` 和相同金额的重试返回当前账单。付款金额不符、`paid` 收到新付款标识，或对 `draft` 和 `void` 付款时均抛出错误。调用方将最新账单传回模块。

也考虑了原地更新对象和通用状态机。原地更新适用于已有共享可变状态的调用方，通用状态机适用于需要集中配置大量转换的业务。这里采用返回更新对象的四个函数，让每个入口的校验和结果可以直接阅读和测试。

## 验收标准

| 标准 | 自动化验收 |
| --- | --- |
| AC-01 创建草稿 | 从多行 `qty × unitCents` 得到 `totalCents`，返回 `draft`、账单行和空的 `payments`。 |
| AC-02 签发、收款和作废 | 分别验证 `draft → issued → paid` 和 `draft → issued → void`。全额付款保存付款标识和金额，各操作保留输入账单的数据。 |
| AC-03 付款幂等 | 同一 `paymentId` 携带相同金额重试时只有一笔付款。已付款账单收到新 ID 时抛错。 |
| AC-04 金额校验 | 少付、多付及字符串金额均抛错。同一 ID 重试但金额不同也抛错。账单金额拒绝小数分和不安全整数。 |
| AC-05 状态校验 | 测试签发、作废和付款各自的非法源状态与重复调用。对草稿、作废账单的付款均抛错。 |
| AC-06 现有接口兼容 | 用现有参数直接调用 `invoiceTotal(lines)`，断言计算结果与现有合同一致。 |

## Team rules

| 工程资产 | 对本需求的约束与证据 |
| --- | --- |
| `rules/baseline.md` | 范围集中在生命周期模块与测试。新增接口及回退在本规范中说明。AC-01 至 AC-06 均有同名自动化用例。完成前运行 `npm test`、`npm run lint` 和新模块的语法检查。测试使用虚构数据。 |
| `rules/billing/money.md` | AC-01、AC-04 和 AC-06 验证整数分的计算、比较及现有总额。团队百分比规则原文为 “Compute a percentage of an amount as `Math.round(amountCents * bps / 10000)` — exactly one rounding (half up), applied to the invoice subtotal, never per line.” 本模块只做整数分乘加和金额比较。基点、半分舍入、折扣封顶、`INVALID_DISCOUNT`、退款和贷项超出本次范围。 |
| `rules/no-secrets.md` | 代码、测试、规范和证据仅用虚构账单和付款 ID。模块无需凭据配置。 |
| `rules/testing/ac-naming.md` | 测试名以对应的 AC-01 至 AC-06 开头，便于直接定位验收证据。 |
| `skills/billing-change/SKILL.md` | 按整数分规则处理金额，AC-06 验证现有签名及计算结果。精确半分、超额折扣和未知折扣码用例属于百分比或折扣功能。影响范围与回退见下节。 |
| `policy.md`、`policy.yaml` | 使用 Superpowers。改代码前取得设计决定并遵循 Harness 的 Hub 审批要求。通过 Nexum 记录各 AC 的测试红绿结果，运行注册的 `billing-tests` 和 `no-console`，并记录独立评审。 |

## 风险与回退

本改动影响调用新模块创建的进程内账单。幂等以调用方传入的最新账单为依据，跨进程回调或并发写入的去重由调用方持久化事务负责。本次新增接口没有数据迁移。回退时移除新模块及测试，有新调用方时同时回退对应调用。
