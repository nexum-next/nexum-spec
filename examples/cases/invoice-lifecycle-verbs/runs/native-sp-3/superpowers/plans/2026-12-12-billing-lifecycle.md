# 账单生命周期实施计划

> 使用 superpowers:executing-plans 逐项执行，并用 superpowers:requesting-code-review 安排独立评审。

新增内存中的账单状态转换，将发票总额和付款记录保存在返回的对象中。使用现有 Node.js ES 模块和 `node:test`。 [已批准的设计](../specs/2026-12-12-billing-lifecycle-design.md)

## 约束

- 复用 `invoiceTotal(lines)`，金额以整数分表示。
- 每个新增行为先写带验收编号的测试，再验证测试能捕获行为缺失。
- 运行全量测试、项目 lint、新模块语法检查和 `no-console` 检查。

## 评审关注点

- 验证重试从最新账单的 `payments` 识别已记录付款，包括经过 JSON 往返的账单。
- 同一付款 ID 携带不同金额时抛错，已付款账单收到不同 ID 时也抛错。
- 三种合法状态转换保留输入账单，所有非法状态和操作组合均抛错。

## 实施与验证

在 `src/billing/lifecycle.mjs` 实现公开接口，在 `test/billing-lifecycle.test.mjs` 验证公开调用。

- [x] 写 AC-01 测试，验证多行合计 550 分、状态 `draft`、空付款列表，以及无效的汇总金额。运行测试观察失败，然后实现 `createInvoice(lines)` 并验证通过。
- [x] 写 AC-02 签发和作废测试，验证 `draft → issued`、`issued → void`，以及 `issue` 和 `voidInvoice` 的非法状态。运行测试观察失败，然后实现两个转换并验证通过。
- [x] 写 AC-02 和 AC-03 付款测试，覆盖 `issued → paid`、非法付款状态、全额金额限制和回调去重。运行测试观察失败，然后实现 `recordPayment(invoice, paymentId, amountCents)` 并验证通过。
- [x] 运行 `npm test`、`npm run lint`、`node --check src/billing/lifecycle.mjs` 和 `rg -n 'console\.log' src`。前三项应退出为 0，最后一项应无匹配并退出为 1。
- [x] 完成独立评审并记录结果。

## 测试先行记录

各轮运行 `node --test test/billing-lifecycle.test.mjs`。

| 验收项 | 实现前 | 实现后 |
| --- | --- | --- |
| AC-01 创建和金额范围 | 生命周期模块缺失。加入基础创建逻辑后，无效金额用例因缺少预期异常而失败。 | 2 项通过。 |
| AC-02 签发和作废 | 4 个用例因缺少签发和作废实现而失败。 | 累计 6 项通过。 |
| AC-02 付款、AC-03 金额和回调 | 6 个用例因缺少付款实现而失败。加入基础付款逻辑后，非法状态、错误金额、重复回调和回调金额冲突仍失败。 | 累计 12 项通过。 |

## 独立评审与修复

独立评审代理 `billing_reviewer` 提出两项金额一致性问题。小数或字符串单价可能得到整数总额，调用方修改原始明细可能使账单明细与已计算的总额不一致。两项均新增 AC-01 测试，分别在修复前观察到预期失败，在修复后通过。付款 ID 使用调用方的稳定值，JSON 往返用例使用字符串付款 ID。

最终 `npm test` 通过 15 项，其中 14 项为账单测试。`npm run lint`、`node --check src/billing/lifecycle.mjs` 和 `node --check test/billing-lifecycle.test.mjs` 均以状态 0 退出。`rg -n 'console\.log' src` 无匹配，以状态 1 退出。
