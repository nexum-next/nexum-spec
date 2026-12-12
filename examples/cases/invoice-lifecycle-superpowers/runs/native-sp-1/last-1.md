团队的 [账单变更规范](<repo>/docs/engineering-standards/policy.md) 要求先由你确认设计，再修改代码。目前代码尚未改动。

拟新增 `src/billing/lifecycle.mjs`，复用 `invoiceTotal(lines)` 计算整数分总额。账单从 `draft` 签发为 `issued`，足额付款后转为 `paid`，也可从 `issued` 作废为 `void`。每次成功转换返回包含 `status` 和 `payments` 的新对象，非法转换抛错。

**请确认是否采用这个设计，并在同一 `paymentId` 携带不同金额时抛错。** 同一 ID、同一金额的重试会直接返回已付款账单，只保留一条付款记录。

基线检查已通过，`npm test` 共 1 项，`npm run lint` 和 `no-console` 均通过。