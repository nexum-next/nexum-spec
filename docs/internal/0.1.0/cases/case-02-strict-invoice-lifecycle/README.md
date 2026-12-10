# Case 02 · Strict：账单生命周期与幂等付款

**目标**：验证一个有复杂业务规则和状态一致性要求的改动，在 Nexum Spec 下能否做到四点：

- 团队 policy 和规约自动生效；
- 关键方案由人确认；
- 确认之后 Agent 自主完成实现和验证；
- 没有重复的工作流，也没有额外的人工卡点。

同时与原生 Codex 做对照。

## 原始需求（两组完全相同）

> 为账单增加生命周期：新增 src/billing/lifecycle.mjs，导出 createInvoice(lines)、issue(invoice)、recordPayment(invoice, paymentId, amountCents)、voidInvoice(invoice)。状态为 draft → issued → paid，issued 状态可以作废为 void。每个函数返回更新后的账单对象（含 status 和 payments 数组）。同一个 paymentId 重复回调只记一次；付款金额必须等于账单总额；非法的状态转换要抛出错误。

## 执行前基线

与 [Case 01](../case-01-lite-patch-todo/README.md) 相同：`examples/todo-api`。原生组把团队标准放在仓库文档里；Nexum 组接入 `team-pack-acme` `v1.0.0`，其中 policy `billing-strict` 要求 `src/billing/**` 的改动至少使用 Strict。

## 结果

| 指标 | 原生 Codex | Nexum Spec（Strict） |
|---|---|---|
| 人工介入 | 0 | **1**（批准方案） |
| Agent 运行时间 | 1 分 49 秒 | 2 分 19 秒（到发出批准请求）+ 12 分 0 秒（批准后到完成） |
| Token | 19,133 | 60,705 |
| 隐藏验收（6 条：状态流转、幂等、金额、作废、非法转换） | 6 / 6 | 6 / 6 |
| 新增测试 | 6 | 9 |
| 代码改动 | 3 个文件 +132（另写了一份设计说明） | 2 个文件 +183 |
| 任务产物 | 无 | spec（9 条验收标准）、plan、独立 review（pass）、evidence（一次验证即通过） |

**行为差异**（额外探测，不在隐藏验收范围内）：

- 两组都没有原地修改账单对象，同一 paymentId 换了金额也都会报错。
- Nexum 组拒绝负数金额的账单行，原生组允许。团队标准 `acme:billing/money` 规定这类计算中的金额不能为负。
- Nexum 组的错误信息会写明期望的状态和实际的状态。

![批准前停下](screenshots/01-approval-request.png)
![一次批准后自主完成](screenshots/02-after-approval.png)

## 复盘

- **policy 生效了吗？** 生效了。需求里没有提 Strict，`billing-strict` 根据路径自动把任务升级为 Strict，并转述了 policy 写明的原因。
- **人审只有一次吗？** 是的。Agent 写完 spec 和计划后请求批准一次；批准后测试先行地实现，交给独立 reviewer 检查，验证通过后关闭任务，中间没有再打断用户。Agent 在批准后调整了计划步骤，验证给出提示，但不要求重新批准。
- **代价**：这是三个案例里代价最高的一个。批准后的 12 分钟主要花在测试先行（每一步先看到测试失败）和独立 review 子 Agent 上；Token 约为原生的 3 倍。
- **正确性**：两组的隐藏验收都全部通过。**原生 Codex 也写出了正确的状态机**，Nexum 组在正确性上没有显著优势，只在负数金额校验上更严格。
- **Nexum Spec 多给了什么**：
  - 一次有记录的人审，批准绑定到 spec 的内容摘要；
  - 一份独立 review 的结论；
  - 9 条验收标准各自对应测试的验证记录。

  如果团队要求“改账单必须先评审方案”，这些就是证据；如果团队不要求，它们就是额外的成本。

## 适用边界

- 这是一个纯内存的状态机，不涉及数据库、并发或真实的支付回调。更复杂的真实系统本案例**没有覆盖**。
- “人工介入 1 次”是 policy 有意设置的，不是缺陷。不需要人审的团队不应该给这类路径设置 policy。
- 只跑了一次，输出每次运行都会有差异。
