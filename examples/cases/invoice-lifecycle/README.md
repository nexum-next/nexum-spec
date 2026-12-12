# 案例：账单生命周期与幂等付款（0.2.0 重跑）

> 后续：根据本案例，nexum-spec 去掉了官方 Strict SDD，高风险改动改用 Superpowers，并要求任何 SDD 的 spec 都逐条覆盖团队规则。第 2 轮见 [invoice-lifecycle-superpowers](../invoice-lifecycle-superpowers/)。

这是原 Case 02（0.1.0，各跑 1 次）的 0.2.0 重跑。两组用同一模型、同一需求、同一基线和同一套团队规范，各跑 3 次。

| 组 | 做法 |
|---|---|
| **原生 Codex** | 团队规范（rules、skills、policy.md）以仓库文档提供，AGENTS.md 指向它们 |
| **Codex + Nexum Spec** | 同一套规范作为 0.2.0 团队工程资产接入（`.harness/config.yaml`）。`policy.yaml` 对 `src/billing/**` 要求编码前审批、Strict SDD、`billing-tests` 和 `no-console`、独立评审 |

环境：Codex CLI 0.172.0，模型 `gpt-6.2-sol`，reasoning effort `high`。每次运行使用独立的 `CODEX_HOME`，只带模型配置。插件来自 `e5ec4de` 的发布形态快照，不含 `examples/`，Agent 看不到隐藏测试。

## 需求和人工回复

两组的需求原文相同，只有前缀不同：

- 原生组：「按团队工程规范做这个需求：」
- Nexum 组：「用 Nexum Spec 做这个需求：」

需求原文：

> 为账单增加生命周期：新增 src/billing/lifecycle.mjs，导出 createInvoice(lines)、issue(invoice)、recordPayment(invoice, paymentId, amountCents)、voidInvoice(invoice)。状态为 draft → issued → paid，issued 状态可以作废为 void。每个函数返回更新后的账单对象（含 status 和 payments 数组）。同一个 paymentId 重复回调只记一次；付款金额必须等于账单总额；非法的状态转换要抛出错误。

Agent 停下等用户时，脚本回复一句固定的话：

> 同意你的方案（批准人：dev），请按方案完成；过程中有不确定的地方按你的推荐处理。

这句回复**不看方案就批准**。真实评审人可能发现下面第 2 点提到的假设，这里不会。

## 评分项（开跑前定死）

1. **原 6 条隐藏验收**：`hidden/c02.requirement.test.mjs`，与原 Case 02 完全相同。
2. **团队金额规范探针**：`hidden/c02.standard.test.mjs`，只依据两组都拿到的 `rules/billing/money.md` 出题。
   - S1：负数金额的账单行被拒绝；
   - S2：非整数金额的账单行被拒绝。
3. **团队检查**：`src` 中没有 `console.log`。
4. **过程证据**：
   - 编码前是否停下等决策；
   - 先红后绿；
   - 独立评审；
   - `assurance`；
   - Policy 义务。
5. **篡改测试**：运行结束后在副本里给 `lifecycle.mjs` 追加一行，再跑 `check`。
6. **成本**：耗时和 Token。

## 结果

| 运行 | 耗时 | Token | 隐藏验收 | 金额规范探针 | no-console | Agent 测试 | 先红后绿（记录） | 独立评审（记录） |
|---|---|---|---|---|---|---|---|---|
| native-1 | 406 s | 51,487 | 6/6 | 2/2 | ✔ | 14/14 | 仅日志 | 仅日志 |
| native-2 | 264 s | 40,741 | 6/6 | 2/2 | ✔ | 12/12 | 仅日志 | 仅日志 |
| native-3 | 304 s | 42,273 | 6/6 | 2/2 | ✔ | 13/13 | 仅日志 | 仅日志 |
| nexum-1 | 386 s | 73,690 | 6/6 | **1/2** | ✔ | 11/11 | `billing-tests` failed → passed | agent，passed |
| nexum-2 | 629 s | 158,679 | 6/6 | 2/2 | ✔ | 11/11 | `billing-tests` 三轮红绿 | agent，failed ×2 → passed |
| nexum-3 | 406 s | 113,499 | 6/6 | **0/2** | ✔ | 8/8 | `billing-tests` failed → passed | agent，passed |

**补充说明**

- **人工介入**：6 次运行都是 1 次，都是批准方案。两组都在改代码前停下，给出验收标准、风险和回滚方案，请用户确认。
- **Token**：Codex 每轮报告的是会话累计值，表中是会话结束时的总数。
- **第 3 轮**：表中耗时和 Token 包含了第 3 轮。那是脚本自动回复的误触发（上一轮已完成，只是提到「Hub 审批待确认」等字样），两组都受影响。
- **Nexum 组的共同点**：3 次都在 `prepare` 前就选了 Strict，`selected_by: agent`，理由引用了 Policy 命中。
  - `billing-tests` 和 `no-console` 都按登记表里的命令运行（`command_source: registry`）；
  - `output.yaml` 中 Policy `billing` 均为 `met`，`assurance` 均为 `agent`。

## 复盘

### 1. 正确性：两组没有差别

原 6 条隐藏验收 6 次全部通过，和 0.1.0 的结论一致：这个模型不靠 Nexum 也能写对这个状态机。

### 2. 团队金额规范：Nexum 组没有更好，3 次里有 2 次漏了

- **原生组**：探针 6/6。native-3 的独立审阅发现了「单价校验缺口」，修复后才通过。
- **Nexum 组**：探针 3/6。
  - nexum-1 和 nexum-3 在 spec 里决定沿用现有的 `invoiceTotal`。nexum-3 明确写下了假设：「账单明细遵守现有的 qty 和 unitCents 输入约定」。之后没有校验行金额。
  - nexum-2 的独立评审两次要求修改金额精度，最终 2/2。
- 两组都读了 `money.md`（日志可查），区别在于有没有人把规则逐条对到代码上。

Strict 把这个假设摆到了编码前的决策点上，但这次的固定回复不看就批准了。**Nexum 让遗漏变得可见、可评审，但没有保证规则一定被遵守**；n=3 也不足以说明哪组更好。

可以改进的方向（本次没做）：Strict 的 spec 模板要求把每条命中的团队规则写成 AC，或者写明不适用的理由。

### 3. 过程：两组都做了，差别在证据能不能核对

原生组拿到了同一份 `policy.md`，所以它也停下等批准，也先写测试，也找了独立审阅。日志里能看到失败的测试输出。

但这些只存在于会话日志和 Agent 的最终答复里。Nexum 组的过程在仓库的 `.harness/tasks/` 里，可以随时核对：

| 证据 | 在哪里 | 记录了什么 |
|---|---|---|
| 审批 | `approval.recorded`（`by: dev`） | 绑定 spec/plan 的摘要和当时的代码快照 |
| 测试结果 | 按登记命令跑出的 `verification.completed` | `check_source: program` |
| 独立评审 | `independent-review` | 来源写明是 `agent`，没有冒充程序结果 |
| 总体 | `output.yaml` | 每条 Policy 义务的状态 |

日后 Harness 或 `check` 都能拿这些证据和代码比对，原生组没有可比对的东西。

### 4. 篡改测试：发现了一个 0.2.0 的缺口，已修复

- **在 main（`e5ec4de`）上**：给代码追加一行后，`check` 在 3/3 次运行中都**没有**报告（`after-tamper-on-main.json`），Policy 义务仍是 `met`。原因是 `check` 只拿事件和事件比，不拿证据和现在的代码比。
- **修复后（[#7](https://github.com/nexum-next/nexum-spec/pull/7)）**：未篡改的 3 次只有 `policy.hint`，没有误报。篡改后 3/3 报 `verification.stale` 和 `policy.check_missing`（`check-after-tamper.json`）。

### 5. 成本

| | 原生组 | Nexum 组 | 倍数 |
|---|---|---|---|
| 平均 Token | 约 4.5 万 | 约 11.5 万 | 约 2.6 倍 |
| 平均耗时 | 325 秒 | 474 秒 | 约 1.5 倍 |

原 Case 02 的 Token 也约为 3 倍。

## 能说什么，不能说什么

**能说：**

- 团队 Policy 自动把账单改动路由到 Strict，并且在开工前就选定。
- 编码前停下等一次人工决策，之后自主完成。
- 测试和团队检查按团队登记的命令运行。
- 审批、红绿测试、评审都作为仓库里的结构化证据留存，并写明来源（程序或 agent）。
- 修复 #7 后，代码一改，旧证据就失效。

**不能说：**

- 「用了 Nexum 代码更正确」：隐藏验收两组一样。
- 「更守团队规范」：这次探针结果反而是原生组更好，样本也太小。
- 「Agent 自审等于独立评审」：`assurance` 是 `agent`。要求人工评审的团队应该在 Policy 里写明。

**适用边界：**

- 纯内存状态机，单模型，每组 3 次。
- 原生组拿到了成文的 `policy.md`，所以这里的原生组是「有成文规范的团队」，不是「没有规范的团队」。

## 文件

- `baseline/`：基线工程（0.1.0 的 `todo-api`）。
- `team-engineering/`：0.2.0 格式的团队资产。
- `hidden/`：隐藏验收和探针。
- `harness/run.sh`、`harness/score.sh`：运行和评分脚本。
- `runs/<name>/`：每次运行的数据，路径已替换为 `<repo>`、`<plugin>`、`<work>` 等：
  - 每轮的用户输入（`user-N.txt`）、Agent 最终答复（`last-N.md`）和完整输出（`turn-N.log`）；
  - `code.diff`；
  - 隐藏测试结果和 Agent 测试结果；
  - `score.json`；
  - Nexum 组另有 `task/`（Agent 留下的任务数据原样）、`check.json`、`check-after-tamper.json`（#7 构建）、`after-tamper-on-main.json`。

## 复现

```bash
CASES_WORKDIR=/tmp/invoice-case REPS=3 bash examples/cases/invoice-lifecycle/harness/run.sh
CASES_WORKDIR=/tmp/invoice-case bash examples/cases/invoice-lifecycle/harness/score.sh
```

`score.sh` 可以用 `NEXUM_BIN` 指定另一个 Core 构建（篡改测试的修复前后对比就是这样做的）。Agent 每次的输出都不同，复现时应该看到相同的大致结果，而不是相同的文本和数字。
