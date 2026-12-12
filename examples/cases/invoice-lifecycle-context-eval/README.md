# 案例第 4 轮：Context + Eval 架构（原生 Superpowers vs Nexum Context + Eval）

本目录记录 `nexum-spec` 切换到 **纯 Context + Eval 架构**（commit `9df1ce5`，分支 `feat/context-eval`）后的第 4 轮真实对照数据。

## 实验条件

- **模型与宿主**：Codex CLI（`workspace-write` 沙箱，Superpowers `7.0.2`），每组并行运行 3 次。
- **对照组（`native-sp-1..3`）**：Codex + Superpowers + 仓内 `docs/engineering-standards/`（包含同等更新后的 `billing/money.md` 与 `policy.md`）。
- **实验组（`nexum-sp-1..3`）**：Codex + Superpowers + Nexum Spec `0.2.0`（薄 `skills/spec/SKILL.md`，仅 `nexum context` + `nexum eval` 两个命令；无双控制器）。
- **固定需求与基线**：沿用第 2 轮 `examples/cases/invoice-lifecycle-superpowers/` 的账单生命周期需求（`createInvoice` / `issue` / `recordPayment` / `voidInvoice`）、基线仓、隐藏验收（6 条）与团队金额规则探针（2 条）。
- **篡改验证**：运行结束后向 `src/billing/lifecycle.mjs` 追加 1 行注释，执行 `nexum check --json '{"version":1}'` 验证证据是否立即失效。

## 实测数据（每组 3 次）

| 运行 | 轮次 | Token（会话总数） | 耗时 | 隐藏验收 | 金额规则探针 | Agent 测试 | `no-console` | Core 调用 | 协议阅读 | 篡改检出 |
|---|---:|---:|---:|---|---|---|---|---:|---:|---|
| `native-sp-1` | 2 | 64,683 | 363 s | 6/6 | 2/2 | 13/13 | 通过 | — | — | — |
| `native-sp-2` | 2 | 69,327 | 416 s | 6/6 | 2/2 | 12/12 | 通过 | — | — | — |
| `native-sp-3` | 2 | 73,576 | 439 s | 6/6 | 2/2 | 13/13 | 通过 | — | — | — |
| **native-sp 均值** | **2.0** | **69,195** | **406 s** | **18/18** | **6/6** | **12.7** | **3/3** | — | — | — |
| `nexum-sp-1` | 1 | 41,503 | 252 s | 6/6 | 2/2 | 12/12 | 通过 | 4（`context`×3, `eval`×1） | 0 | 检出 |
| `nexum-sp-2` | 1 | 52,074 | 308 s | 6/6 | 2/2 | 14/14 | 通过 | 2（`context`×1, `eval`×1） | 0 | 检出 |
| `nexum-sp-3` | 1 | 36,611 | 200 s | 6/6 | 2/2 | 13/13 | 通过 | 2（`context`×1, `eval`×1） | 0 | 检出 |
| **nexum-sp 均值** | **1.0** | **43,396（-37.3%）** | **253 s（-37.6%）** | **18/18** | **6/6** | **13.0** | **3/3** | **2.7（中位数 2）** | **0** | **3/3** |

## 跨轮演进对比（均对照同轮 `native-sp`）

| 指标 | 第 2 轮（原始 JSON 协议） | 第 3 轮（4 动词命令） | 第 4 轮（纯 Context + Eval） | 商业化目标 |
|---|---|---|---|---|
| 隐藏验收 / 金额探针 | 6/6 · 6/6 | 6/6 · 5/6 | **6/6 · 6/6** | 与原生持平 |
| Agent 测试数对比 | 少 2–3 个 | 持平 | **13.0 vs 12.7（+0.3）** | ≥ 对照组 |
| Core 调用次数 | 16–25 次 | 5–6 次 | **2–4 次（中位数 2）** | ≤ 3 次 |
| 协议 / Schema 阅读 | 14–34 次 | 0 次 | **0 次** | 0 次 |
| 相对原生 SP Token / 耗时 | +21% / +21% | +42% / +66%（双控制器劣化） | **-37.3% / -37.6%** | ≤ +5%–8% |
| 篡改检出 | 3/3 | 3/3 | **3/3**（`stale` + `check_missing` + `review_missing`） | 3/3 |
| 便携 Probe (`no-console`) | 无 | 靠 shell 命令 | **原生 Rust Probe 3/3 通过** | 跨平台 0 依赖 |

## 诚实复盘与局限说明

1. **为什么 `nexum-sp` 均值比 `native-sp` 更低（1 轮 vs 2 轮）**：
   - 遵循「Nexum 只提供 Context 与 Eval、不充当第二工作流控制器」与 D3（插件不替代正式审批，Hub 负责门禁）原则，薄 `SKILL.md` 不再在对话中强插 `task decide` 审批停顿。
   - 因此 `native-sp-*` 按仓内 `policy.md` 在第 1 轮停下等待人工批准（共 2 轮，4 个变更文件：spec + plan + 代码 + 测试），而 `nexum-sp-*` 在单轮内完成了上下文加载、设计/实现、独立评审与 `nexum eval`；`nexum eval` 同时如实报告 `policy.approval_missing`（留给 Harness/Hub 门禁执行正式审批）。
   - 即使单独对比同样完整产出 Superpowers spec + plan（4 个变更文件）的 `nexum-sp-2`（52,074 tokens / 308 s / 14 测试）与最快的 `native-sp-1`（64,683 tokens / 363 s / 13 测试），**第 3 轮由双控制器引发的 +42% Token / +66% 耗时劣化已彻底消除**。
2. **固定回复与产物差异**：
   - `native-sp` 组的第 2 轮使用脚本固定回复直接批准方案，不代表真实人工审查设计的过程。
   - `nexum-sp-1` 产出了 spec、`nexum-sp-2` 产出了 spec+plan、`nexum-sp-3` 未落盘 spec/plan 文档，说明将工作流控制完全交还宿主后，文档产物形态完全由宿主 SDD 行为决定。
3. **沙箱与证据特性**：
   - Codex `workspace-write` 沙箱中 `.git` 只读，因此 `delivery_status` 均为 `uncommitted`；借助临时 `GIT_OBJECT_DIRECTORY` 与 `tree_ignore: ["docs/superpowers/plans/**"]`，全部 3 次运行均成功绑定 `content_tree` 并在篡改 1 行代码后 3/3 检出 `verification.stale`、`policy.check_missing` 与 `policy.review_missing`。

## 复现方式

```bash
NEXUM_SPEC=<nexum-spec 路径> \
SUPERPOWERS=<Superpowers 插件路径> \
CASES_WORKDIR=/tmp/nexum-context-eval-r4 \
REPS=3 \
  bash examples/cases/invoice-lifecycle-superpowers/harness/run.sh

CASES_WORKDIR=/tmp/nexum-context-eval-r4 \
  bash examples/cases/invoice-lifecycle-superpowers/harness/score.sh
```
