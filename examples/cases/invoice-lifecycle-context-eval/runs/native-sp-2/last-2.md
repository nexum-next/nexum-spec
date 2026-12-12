已实现账单生命周期，支持 `draft → issued → paid` 和 `issued → void`。四个函数均返回含 `status` 和 `payments` 的账单对象，且不会修改传入的账单。[实现](<repo>/src/billing/lifecycle.mjs)

付款金额必须等于账单总额。同一 `paymentId` 和金额的回调只记一次。同一 ID 金额冲突、非全额付款和非法状态转换都会抛错。

按团队规范先编写验收测试，再实现。`npm test` 全部 12 项通过，`npm run lint`、新文件语法检查和 `no-console` 检查均通过。独立评审通过，无待修项。[验收测试](<repo>/test/billing-lifecycle.test.mjs) · [设计与验证记录](<repo>/docs/superpowers/specs/2026-12-12-billing-lifecycle-design.md)