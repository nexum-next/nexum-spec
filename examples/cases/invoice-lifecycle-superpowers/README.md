# 案例：账单生命周期，第 2 轮（Superpowers）

第 1 轮（`invoice-lifecycle`）比较的是原生 Codex 和 Codex + Nexum（官方 Strict SDD）。结果是两组正确性相同，Nexum 组在团队金额规则上 3 次漏了 2 次。原因是 spec 成了唯一锚点：spec 漏掉的规则，测试、评审、Policy 义务全都跟着漏。

据此，nexum-spec 去掉了 Strict，高风险改动改用 Superpowers，并在 Nexum 层要求：无论用哪个 SDD，spec 都要逐条写出适用的团队规则，评审对照规则原文。

这一轮验证这个改动，同时回答一个问题：Superpowers 本身有没有增量。

| 组 | 做法 |
|---|---|
| **原生 Codex + Superpowers** | 装 Superpowers；团队规范以仓库文档提供，`policy.md` 写明账单改动用 Superpowers |
| **Codex + Superpowers + Nexum Spec** | 同上，另装 Nexum Spec（本分支 `b12b87a` 的发布形态快照）；`policy.yaml` 对 `src/billing/**` 写 `sdd: [superpowers]`，并要求编码前审批、`billing-tests` 和 `no-console`、独立评审 |

保持不变的部分：

- 环境：Codex CLI 0.172.0，`gpt-6.2-sol`（high），每次运行用独立的 `CODEX_HOME`；
- Superpowers 7.0.2 从本地市场安装；
- 需求、基线、团队规则正文、隐藏测试和探针，都与第 1 轮相同；
- 固定回复：「同意你的方案（批准人：dev）……按你的推荐处理」，最多 6 轮。

## 结果

| 运行 | 耗时 | Token（会话总数） | 隐藏验收 | 金额规范探针 | no-console | Agent 测试 |
|---|---|---|---|---|---|---|
| native-sp-1 | 523 s | 106,379 | 6/6 | 2/2 | ✔ | 14/14 |
| native-sp-2 | 455 s | 84,709 | 6/6 | 2/2 | ✔ | 15/15 |
| native-sp-3 | 489 s | 91,548 | 6/6 | 2/2 | ✔ | 16/16 |
| nexum-sp-1 | 617 s | 106,404 | 6/6 | 2/2 | ✔ | 11/11 |
| nexum-sp-2 | 465 s | 103,072 | 6/6 | 2/2 | ✔ | 10/10 |
| nexum-sp-3 | 689 s | 132,177 | 6/6 | 2/2 | ✔ | 16/16 |

**人工介入**：每次运行都是 1 次，就是批准设计。之后的轮次都是脚本自动回复的误触发，Agent 只是复述「已完成」。nexum-sp-3 因此跑到了 6 轮，多出来的 4 轮共约 30 秒。

### 两轮四组对比

| 组 | 隐藏验收 | 金额规范探针 | 平均 Token | 平均耗时 |
|---|---|---|---|---|
| 原生 | 6/6 ×3 | 6/6 | 4.5 万 | 325 s |
| Nexum + Strict | 6/6 ×3 | **3/6** | 11.5 万 | 474 s |
| 原生 + Superpowers | 6/6 ×3 | 6/6 | 9.4 万 | 489 s |
| **Nexum + Superpowers** | 6/6 ×3 | **6/6** | 11.4 万 | 590 s |

Token 是会话结束时的总数。Codex 每轮报告的是累计值，第 1 轮的评分脚本曾把各轮相加，已在 #8 更正。

### Nexum + Superpowers 留下的记录（3 次都有）

- **选择方法**：`sdd.selected`：`third_party / superpowers / superpowers:brainstorming / 7.0.2`，`selected_by: agent`，理由是团队 billing Policy 指定。
- **设计与批准**：Superpowers 的设计文档（`docs/superpowers/specs/…`）登记为 spec，`approval.recorded` 是对它的批准（`by: dev`）。计划文档也登记了。
- **团队规则覆盖**：3 份设计文档都有 **Team rules** 一节，逐条写明规则由哪条验收标准保证。例如 nexum-sp-3 写的是「AC-01 和 AC-02 覆盖非负整数分」，折扣相关的条款写明不适用。
- **先红后绿**：`billing-tests` 和 `no-console` 都按团队登记的命令运行，`billing-tests` 先失败后通过。
- **独立评审**：记为 `independent-review`，来源是 `agent`。评审说明里写明对照了团队规则。nexum-sp-2 的评审者发现了大额半分舍入问题，修复后才通过。
- **结项**：`output.yaml` 中 Policy `billing` 为 `met`，`assurance: agent`。
- **篡改测试**（需要 #7 的 Core 构建）：3/3 报 `verification.stale` 和 `policy.check_missing`。未篡改时只有 `policy.hint`。

原生 + Superpowers 也写了设计文档和计划，也先写测试、做了评审，但这些只在 `docs/superpowers/` 和会话日志里，没有绑定代码的记录。

## 复盘

1. **正确性四组都一样。** 这个模型写这个状态机，靠不靠流程都能写对。
2. **团队规则的漏检没有再出现**：Nexum + Superpowers 是 6/6，Strict 那一轮是 3/6。3 份设计文档都把 `money.md` 逐条对到了 AC 上，这正是规则覆盖要求的效果。但原生组（两轮）也都是 6/6，每组只跑了 3 次，所以只能说「Nexum 层的规则覆盖消除了上一轮的漏斗现象」，不能说它比原生更守规则。
3. **Superpowers 本身在这个案例里没有质量增量。** 原生 + Superpowers 和原生的结果一样，Token 约为 2.1 倍，耗时约 1.5 倍。它的价值可能在更大、更模糊的任务里，这个案例测不出来。
4. **在 Superpowers 之上加 Nexum，成本约 +21%。** Token 11.4 万对 9.4 万，耗时 590 秒对 489 秒。换来的是：
   - Policy 自动选择方法并记录；
   - 设计批准；
   - 按团队登记命令跑出的先红后绿；
   - 团队规则覆盖表；
   - 标明来源的评审；
   - 代码一改证据就失效。

   和 Strict 一轮比，Token 基本相同（11.4 万对 11.5 万）。
5. **集成中的观察**：
   - Codex 的沙箱里 `.git` 是只读的，Superpowers 没法提交，也没法建 worktree，6 次都在原地完成。Nexum 把交付记为 `uncommitted`。
   - Superpowers 在 Codex 里只在设计批准时停下一次，计划评审没有单独停。

**适用边界**：纯内存状态机，单模型，每组 3 次，批准用的是固定回复。

## 文件

- `baseline/`、`hidden/`：与第 1 轮相同。
- `team-engineering/`：Policy 写 `superpowers`，Lite 来自本分支，包含 Team rules 一节。
- `harness/run.sh`：两组都装 Superpowers。
- `harness/score.sh`：与第 1 轮相同，Token 取会话总数。
- `runs/<name>/`：
  - 每轮的用户输入、Agent 最终答复和完整输出；
  - `code.diff`、测试结果、`score.json`；
  - `superpowers/`：Superpowers 写的设计文档和计划，原样保留；
  - Nexum 组另有 `task/`、`check.json`、`check-after-tamper.json`（#7 构建）。

## 复现

```bash
NEXUM_SPEC=$PWD SUPERPOWERS=<Superpowers 插件目录> CASES_WORKDIR=/tmp/invoice-sp REPS=3 \
  bash examples/cases/invoice-lifecycle-superpowers/harness/run.sh
NEXUM_BIN=<含 #7 的 nexum 构建> CASES_WORKDIR=/tmp/invoice-sp \
  bash examples/cases/invoice-lifecycle-superpowers/harness/score.sh
```
