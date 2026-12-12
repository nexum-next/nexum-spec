已按 dev 批准的方案完成账单生命周期。四个导出函数支持 `draft → issued → paid` 和 `issued → void`。付款必须等于账单总额，同一 `paymentId` 和金额的回调只记录一次，金额冲突或非法状态转换会抛错。[账单实现](<repo>/src/billing/lifecycle.mjs)

创建账单时会复制行项目，并拒绝负数行小计和超出安全整数范围的金额，避免总额计算丢失精度。

AC-01 至 AC-06 均按先失败、后通过的顺序验证。复核时 `npm test` 的 14 项测试全部通过，lint、新文件语法检查和 `no-console` 检查也通过。独立复审没有遗留问题。[验收测试](<repo>/test/billing-lifecycle.test.mjs)