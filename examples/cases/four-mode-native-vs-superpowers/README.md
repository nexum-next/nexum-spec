# 案例第 5 轮：四模式实测对照（Native / Nexum Lite SDD / Native Superpowers / Nexum Full SDD）

本目录记录 `nexum-spec` `v0.3.0`（`Lite SDD = Context + Native Agent + Eval`、`Full SDD = Context + Superpowers + Eval`）在两个真实场景下的四方对照评测结果。

## 实验条件

- **模型与宿主**：`codex-cli 0.172.0`（`workspace-write` 沙箱）+ `Superpowers 7.0.2`，每个场景 4 组 × 2 次重复 = 8 路并行（总计 **16 次真实运行**）。
- **四组对照**：
  1. `native`：原生 Codex + 仓内 `docs/engineering-standards/` + `AGENTS.md`
  2. `nexum-lite`：Codex + `nexum-spec`（无 Superpowers）+ `.harness/config.yaml` 连接团队资产仓
  3. `native-sp`：Codex + `Superpowers 7.0.2` + 仓内 `docs/engineering-standards/`
  4. `nexum-full`：Codex + `Superpowers 7.0.2` + `nexum-spec` + `.harness/config.yaml` 连接团队资产仓
- **两个场景**：
  - **场景 A（日常标准需求）**：`todo-api` 增加 `toggleTodo`、`listTodos({ done })`、`getTodoStats` 与对应 HTTP 路由（6 条隐藏验收；未命中 `billing` 高风险策略；仓库未配置 `.harness/config.yaml checks:`）。
  - **场景 B（高风险复杂需求）**：沿用 `invoice-lifecycle` 账单生命周期（6 条隐藏验收 + 2 条金额整数分探针；命中 `billing` 高风险策略：`approval: before_code`、`sdd: [superpowers]`、`checks: [billing-tests, no-console]`、`review: independent`）。

## 场景 A：日常标准需求实测均值（每组 2 次）

| 组别 | 轮次 | 耗时 | Token | 隐藏验收 | 领域规则误注入 | 强写 Spec | 记录 SDD | 沉淀检查项 | 篡改检出 |
|---|---:|---:|---:|---|---|---|---|---|---|
| `native`（原生 Codex） | 1.0 | 110 s | 190,891 | 12/12 | — | 0 | — | — | — |
| **`nexum-lite`** | **1.0** | **146 s** | **194,599 (+1.9%)** | **12/12** | **0/2** | **0/2** | **`native`** | `lint, no-console, test` | **2/2** |
| `native-sp`（原生 SP） | 1.0 | 145 s | 203,596 | 12/12 | — | 0 | — | — | — |
| **`nexum-full`** | **1.0** | **136 s (-6.2%)** | **203,209 (-0.2%)** | **12/12** | **0/2** | **0/2** | **`native`** | `lint, no-console, test` | **2/2** |

## 场景 B：高风险账单需求实测均值（每组 2 次）

| 组别 | 轮次 | 耗时 | Token | 隐藏验收 | 金额探针 | SP 文档 | 记录 SDD | 改前审批 (`--checkpoint`) | Policy 状态 | 篡改检出 |
|---|---:|---:|---:|---|---|---|---|---|---|---|
| `native`（原生 Codex） | 2.0 | 302 s | 203,748 | 12/12 | 4/4 | 0 | — | — | — | — |
| `nexum-lite` | 2.0 | 328 s | 208,839 (+2.5%) | 12/12 | 4/4 | 2 | `superpowers`\* | 2/2 | 2/2 `met` | 2/2 |
| `native-sp`（原生 SP） | 2.0 | 527 s | 237,940† | 12/12 | 4/4 | 2 | — | — | — | — |
| **`nexum-full`** | **2.0** | **422 s (-19.9%)** | **238,430 (+0.2%)** | **12/12** | **4/4** | **2** | **`superpowers`** | **2/2** | **2/2 `met`** | **2/2** |

> † `native-sp-1` 首轮出现 Codex token 统计异常偏低（547 s 仅计 55,759 tokens），Token 对比取正常的 `native-sp-2`（237,940）。
> \* 在初版实测中，未安装 Superpowers 插件的 `nexum-lite` 组看到策略建议后自行创建了 `docs/superpowers/` 文档触发了自动探测；`v0.3.0` 正式版已收敛为“需同时满足宿主已安装 Superpowers 且 diff 含 `docs/superpowers/` 才自动记为 `superpowers`”。

## 关键发现

1. **Lite SDD 真正零侵入且极低成本**：场景 A 下 `nexum-lite` 相对原生 Codex 仅增 **+1.9% Token**、保持 1 轮交互、0 份强写 Spec、0 次无关领域规则泄漏，同时通过 `--check` 自动把真实 `test` + `lint` 绑定到代码树哈希，篡改检出 100%。
2. **Full SDD 实现 100% Policy `met`**：借助新增的本地会话锚点与 `nexum eval --checkpoint --approved-by <name>`，`nexum-full` 完整保留了 Superpowers 的 2 轮方案确认与设计/计划文档，Policy 合规率从第 4 轮的 `0/3 met` 提升至 `2/2 met`（无 `approval_missing` / `approval_late`），且耗时比原生 Superpowers 快 19.9%。
3. **协议 v1 零误差兼容**：全部 8 份真实评测产出的 `.harness/tasks/<id>/` 均以 0 Error 通过 Nexum Coding Harness 的 `protocolV1.ts` 导入校验。
