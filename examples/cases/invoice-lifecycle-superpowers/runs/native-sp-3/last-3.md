账单生命周期已按 dev 批准的方案实现。支持 `draft → issued → paid` 和 `issued → void`，仅接受全额付款，同一 `paymentId` 和金额的回调只记一次。非法状态转换或金额不符时抛错。[实现](<repo>/src/billing/lifecycle.mjs)

独立评审发现的逐行金额校验、嵌套明细复制和空付款 ID 问题均已修复，并补了回归测试。重新验证后，16 项测试全部通过，lint、模块语法和 `no-console` 检查也通过。[验收与评审记录](<repo>/docs/superpowers/plans/2026-12-12-invoice-lifecycle.md)

`.git` 为只读，改动保留在工作区，尚未提交。