# 账单生命周期实现计划

**目标**　实现草稿、签发、全额付款和作废，并按付款 ID 幂等处理回调。

**设计**　[账单生命周期设计](../specs/2026-12-12-billing-lifecycle-design.md)

**文件**　`src/billing/lifecycle.mjs` 导出四个生命周期函数，`test/billing-lifecycle.test.mjs` 通过 Node 内置测试框架验证公开接口。

## 测试、实现与交付

- [x] 按验收标准写测试。AC-01 断言两行账单合计为 `600` 分，验证空账单以及小数分、负总额和安全整数范围。AC-02 断言签发和作废返回新对象，并保留调用前的账单。AC-03 断言恰好全额时记录付款，少一分、多一分及字符串金额会抛出错误。AC-04 断言相同回调返回原账单，同一 ID 的金额冲突会抛出错误。AC-05 检查四种状态下禁止的操作。AC-06 以旧签名调用 `invoiceTotal(lines)` 并验证结果。
- [x] 在新增实现前运行 `nexum task verify --expect fail --id billing-tests`，确认测试因生命周期模块尚未实现而失败。
- [x] 实现 `createInvoice(lines)`、`issue(invoice)`、`recordPayment(invoice, paymentId, amountCents)` 和 `voidInvoice(invoice)`，沿用 `invoiceTotal`，按函数分别检查状态，并在付款时处理已支付账单的重放。
- [x] 运行 `npm test`、`npm run lint`、`node --check src/billing/lifecycle.mjs` 和 `git diff --check`，全部通过。
- [x] 由独立评审员按设计和团队规则评审，重点检查整数分边界、付款重放及终止状态。针对评审发现的半分精度、重复读取行数据和数值 ID 重放，先复现三个失败用例，再修复并通过全量测试。

在独立评审员复核最终实现后，通过 `nexum task verify --id independent-review` 记录评审结果，然后运行 `nexum task done`，复跑团队检查并生成交付记录。
