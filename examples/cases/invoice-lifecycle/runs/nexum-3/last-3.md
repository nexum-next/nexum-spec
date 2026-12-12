`dev` 的批准已登记，账单生命周期已按 Nexum Strict SDD 完成。[实现](<repo>/src/billing/lifecycle.mjs)

模块支持 `draft → issued → paid` 和 `issued → void`，只接受等于账单总额的付款。相同付款回调只入账一次，金额冲突或非法状态转换会抛错。

全库 8 项测试、`no-console`、lint、模块语法检查和独立评审均通过。本地 `billing` Policy 状态为 `met`。改动留在工作区，尚未提交，Hub 正式批准尚未核实。[Nexum 交付记录](<repo>/.harness/tasks/01a2679e-1582-72e0-af84-afeb2d4ee927/output.yaml)