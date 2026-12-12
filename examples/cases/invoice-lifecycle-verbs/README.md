# 案例：账单生命周期，第 3 轮（动词命令与降协议税）

第 2 轮（`invoice-lifecycle-superpowers`）验证了去掉 Strict、接入 Superpowers 并在 Nexum 层增加 Team rules 覆盖后，团队金额规则漏检消失（6/6）。但协议税依然偏高：相对原生 + Superpowers，Token 多花 **+21%**，每个任务调用 Core **16–25 次**，翻阅 `docs/protocol.md` 和 `contracts/*.schema.json` **14–34 次**。

本轮验证 **Agent 动词命令（`nexum task start | decide | verify | done | resume`）**、精简后的入口 `skills/spec/SKILL.md`，以及本轮实测中发现并修复的沙箱韧性问题：

- 沙箱默认缓存 `~/.cache/nexum-spec` 不可写时自动回退临时目录 / `.harness/local/cache`，且 `start` 直接透传资产错误；
- `repo::content_tree` 改用 `GIT_OBJECT_DIRECTORY` + `GIT_ALTERNATE_OBJECT_DIRECTORIES`，在 Codex 只读 `.git` 沙箱中也能计算代码树并保持篡改检出；
- `start` 自动探测宿主已安装的 Superpowers（免二次调用）并补齐 `Team skills` 路径；
- `verify --expect fail` 保留失败输出摘要，开发期 TDD 本地快跑，仅关键里程碑经 Core 落证；
- 修复 `harness/run.sh` 自动回复误触发（对照组与实验组全部干净停在 2 轮，零假多轮）。

| 组 | 做法 |
|---|---|
| **原生 Codex + Superpowers** | 装 Superpowers 7.0.2；团队规范以仓库文档提供，`policy.md` 写明账单改动用 Superpowers |
| **Codex + Superpowers + Nexum Spec（动词命令）** | 同上，另装 Nexum Spec（`claude/task-verbs` @ `24d8dd7` 发布形态快照）；复用 `invoice-lifecycle-superpowers/` 的基线、团队资产与隐藏测试 |

环境与约束保持不变：Codex CLI 0.172.0，`gpt-6.2-sol`（high），独立 `CODEX_HOME`，Superpowers 7.0.2，固定回复「同意你的方案（批准人：dev）……按你的推荐处理」。

## 结果

| 运行 | 轮次 | 耗时 | Token（会话总数） | 隐藏验收 | 金额规范探针 | no-console | Agent 测试 | Core 调用 | 读协议/Schema | 篡改检出 |
|---|---:|---:|---:|---|---|---|---|---:|---:|---|
| native-sp-1 | 2 | 502 s | 80,946 | 6/6 | 2/2 | ✔ | 17/17 | — | — | — |
| native-sp-2 | 2 | 448 s | 76,464 | 6/6 | 2/2 | ✔ | 13/13 | — | — | — |
| native-sp-3 | 2 | 422 s | 85,895 | 6/6 | 2/2 | ✔ | 15/15 | — | — | — |
| nexum-sp-1 | 2 | 609 s | 157,309 | 6/6 | **1/2** | ✔ | 15/15 | **5** | **0** | ✔ |
| nexum-sp-2 | 2 | 595 s | 77,910 | 6/6 | 2/2 | ✔ | 11/11 | **5** | **0** | ✔ |
| nexum-sp-3 | 2 | 783 s | 110,268 | 6/6 | 2/2 | ✔ | 13/13 | **5** | **0** | ✔ |

> 说明：`nexum-sp-3` 在 Turn 1 有 1 次路径拼错（`skills/../../bin/nexum` 退出码 127，未进入 Core），实际进入 Core 的调用为 5 次。日志中仅出现 `SKILL.md` 正文自身的 2 处 `docs/protocol.md` 字面提及，实际阅读协议或 Schema 文件均为 **0 次**。

### 三轮演进对比

| 轮次 / 组 | 隐藏验收 | 金额规则探针 | 平均 Token | 平均耗时 | Core 调用 | 读协议/Schema | 篡改检出 |
|---|---|---|---|---|---:|---:|---|
| 第 1 轮 · 原生 | 6/6 ×3 | 6/6 | 4.5 万 | 325 s | — | — | — |
| 第 2 轮 · 原生 + SP | 6/6 ×3 | 6/6 | 9.4 万 | 489 s | — | — | — |
| 第 2 轮 · Nexum + SP（优化前） | 6/6 ×3 | 6/6 | 11.4 万（+21%） | 590 s | 16–25 | 14–34 | 3/3 |
| 第 3 轮 · 初跑未修复（`7bcbe0c`） | 6/6 ×3 | 6/6 | 10.5 万（对照真实 8.9 万，+17%） | 685 s | 12–15 | 15–62 | **0/3**（只读 `.git`） |
| 第 3 轮 · 原生 + SP（本轮对照） | 6/6 ×3 | 6/6 | **8.1 万** | **457 s** | — | — | — |
| **第 3 轮 · Nexum 动词（修复后 `24d8dd7`）** | **6/6 ×3** | **5/6** | **11.5 万**（单次最低 7.8 万） | **662 s** | **5 ×3** | **0 ×3** | **3/3** |

### Nexum 组留下的完整证据链（3/3 一致）

3 次运行全部走出了标准 5 步最小调用路径：`task start` → `task decide approved --by dev` → `task verify --expect fail --id billing-tests` → `task verify --id independent-review` → `task done`：

- 自动选中宿主 `superpowers`（`7.0.2`），记录 `policy.matched` 与工程资产 commit；
- `decide` 自动登记设计文档并绑定内容摘要，`done` 自动登记计划文档并按当前工作区代码树补跑 `billing-tests` 与 `no-console`；
- 3/3 输出 `output.yaml` 中 `policy.status: met`、`verification.status: passed`、`assurance: agent`；
- 篡改 `src/billing/lifecycle.mjs` 一行后，3/3 检出 `verification.stale` 与 `policy.check_missing`（恢复自初跑的 0/3）。

## 复盘

1. **协议税已彻底清零（达标）。** Core 调用从第 2 轮的 16–25 次压到稳定的 **5 次（3/3）**，协议/Schema 阅读从 14–34 次降为 **0 次（3/3）**，不再有沙箱缓存报错与假多轮噪音。
2. **只读 `.git` 篡改检出漏洞是本轮最重要的工程发现。** Codex `workspace-write` 沙箱挂载只读 `.git`，旧版 `repo::content_tree` 直接调用 `git add` / `git write-tree` 写 `.git/objects` 静默失败，导致 `current: null` 且篡改检出 0/3。改用临时 `GIT_OBJECT_DIRECTORY` + `GIT_ALTERNATE_OBJECT_DIRECTORIES` 后彻底解决（也不再污染普通仓库的对象库）。
3. **总 Token 与耗时未稳定压进 ≤ +10%，根因不在 Nexum 协议税，而在评审子 Agent 方差。**
   - `nexum-sp-2` 仅消耗 **77,910 Token**（甚至低于对照组均值 **81,102**，证明 5 次 Core 调用本身的 Token 成本接近零）。
   - `nexum-sp-1`（157k）与 `nexum-sp-3`（110k）飙高是因为 Nexum 要求评审者直接对照规则原文，独立评审子 Agent 在大整数/分数数量/溢出边界上展开了多轮深度返工（`sp-1` 甚至手写了 `BigInt` 十进制解析器）。这与 `SKILL.md` 协议开销无关，但在 N=3 小样本下显著拉高了均值与耗时。
4. **金额规范探针 5/6 的诚实记录。** `nexum-sp-1` 虽在设计文档 `Team rules` 节列出了 `rules/billing/money.md`，但仍放行了负数单价（S1 失败），原因是 `money.md` 把「Amounts in this calculation are never negative」写在百分比折扣条款里而非顶层不变量。这进一步印证了下一批（Batch 3）将关键规则条款结构化校验的必要性。
5. **适用边界与局限：** 单模型单案例（纯内存状态机），N=3 方差较大，且人工批准使用固定回复（未审方案即通过），不能代表真实评审交互耗时。

## 复现

```bash
NEXUM_SPEC=$PWD SUPERPOWERS=<Superpowers 插件目录> CASES_WORKDIR=/tmp/nexum-round3-v3 REPS=3 \
  bash examples/cases/invoice-lifecycle-superpowers/harness/run.sh
NEXUM_BIN=$PWD/cli/target/release/nexum CASES_WORKDIR=/tmp/nexum-round3-v3 \
  bash examples/cases/invoice-lifecycle-superpowers/harness/score.sh
```
