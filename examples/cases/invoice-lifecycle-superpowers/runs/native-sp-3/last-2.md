已实现账单生命周期，支持 `draft → issued → paid` 和 `issued → void`。付款金额必须等于账单总额，同一 `paymentId` 和金额的重复回调只记一次。金额不符或状态转换非法时会抛错。[lifecycle.mjs](<repo>/src/billing/lifecycle.mjs)

独立评审发现的三处问题均已修复并补上回归测试：逐行校验整数分金额、深拷贝账单明细、拒绝缺失或空白的付款 ID。`npm test` 共 16 项通过，`npm run lint`、新模块语法检查和 `no-console` 检查均通过。[验收与评审记录](<repo>/docs/superpowers/plans/2026-12-12-invoice-lifecycle.md)

当前环境的 `.git` 为只读，改动已保留在工作区，尚未提交。