# Nexum Spec 0.1 发布就绪评审

> 评审日期：2026-12-08。依据是当前源码、自动化测试、本机实测和一次真实 Agent 运行。
> 本轮只做评审，没有修改产品代码。凡是没有实际运行过的内容，一律标注 **NOT VERIFIED**。

## 结论

**现在还不能对外发布。**

插件的确定性部分已经可靠，团队扩展机制也已成型。真正的阻塞只有两类：

1. **没有可安装的发布物。** 公开仓库不存在，源码没有任何提交和版本标签。
2. **真实 Agent 验收严重不足。** 两个宿主都没有用“安装插件”这条路径跑过真实 Agent；整个矩阵只有 1 个场景通过（Codex R2，而且走的是仓库级 Skill，不是插件安装）。

另外，探测中发现 3 个真实缺陷（P1-1 到 P1-3），**已于 2026-12-08 修复**，并新增 5 个回归测试，测试总数 24/24 通过。修复的影响见 CHANGELOG。

---

## 1. 当前版本与源码基线

| 项目 | 值 |
|---|---|
| 版本 | 0.1.0（`.claude-plugin`、`.codex-plugin`、marketplace 三处一致，`check-manifests` 通过） |
| 源码位置 | 本机 `~/personal/code/nexum-spec`，分支 `main` |
| 提交状态 | **没有任何提交、没有标签、没有 remote**。基线以工作区为准：68 个文件，内容摘要 `f0ada65819d865b8`（统计时排除本文件和 REVIEW-BRIEF.md） |
| 公开仓库 | `nexum-next/nexum-spec` **不存在**；README、manifest 和 `templates/project.yaml` 里的地址都是占位符 |
| 实测环境 | macOS、Node v25.2.1、Claude Code 2.1.332、Codex CLI 0.172.0 |
| 相关 | Hub 文档中心已有 5 篇 Nexum Spec 文档（nexum-next/Nexum#23，已合并）。但该仓库是 **PRIVATE**，外部用户看不到 |

## 2. 已完成且经过验证的能力

“验证方式”一列写明了证据的级别：单元测试、本机命令实测、真实 Agent。三者不能互相替代。

| 能力 | 验证方式 | 结果 |
|---|---|---|
| 内部脚本的确定性行为：状态机、审批摘要、证据绑定、policy 复核、团队包锁定、standards 漂移、setup 幂等、Schema 一致；以及 P1-1 到 P1-3 的回归测试 | 单元测试 24 项 | 24/24 通过 |
| 端到端链路：建团队包 → 初始化 → Lite 跑到 done → 计费改动路由到 Strict → 批准前拦截（退出码 3）→ `check` 0 告警 | 本机命令实测 `examples/try-it.sh` | 通过 |
| 插件安装、启用、卸载、移除 marketplace（从本地源码） | 本机命令实测，Claude Code 与 Codex 各用隔离的 home | 两个宿主均通过 |
| Claude Code 插件结构校验 | `claude plugin validate .` | 通过，2 条警告：没有图标；根目录的 CLAUDE.md 不会作为插件上下文 |
| CI 接入流程：全新克隆 → `packs sync` → `check` | 本机命令实测 | 退出码 0；未同步时正确报错 |
| Lite 新功能全流程（R2）：定档、注入 standards、5 条 AC 追溯、验证 PASS、done | **真实 Agent**：Codex 0.172.0 | 通过。注意 Skill 是作为**仓库级 Skill**（`.agents/skills`）加载的，**没有走插件安装路径** |
| 初始化存量仓库：探测命令；已有 AGENTS.md / CLAUDE.md 时只追加受管理块 | 本机命令实测与单元测试 | 通过（发现 P1-3 的重复问题） |
| Skill 中引用的命令与参数和脚本一致 | 静态核对 9 个 Skill 中全部 `nexum …` 用法 | 一致 |

## 3. 首发阻塞项 P0

| # | 类型 | 问题 | 依据 | 处理 |
|---|---|---|---|---|
| P0-1 | 交付缺失 | 没有可安装的发布物：公开仓库不存在，源码零提交、零标签。README 中的安装命令、`git clone` 地址、manifest 的 homepage 和 repository、项目模板里的文档链接全部指向不存在的地址 | `gh repo view nexum-next/nexum-spec` 返回仓库不存在；`git log` 显示没有提交 | 确定公开仓库与组织名，替换所有占位地址，首次提交并打 `v0.1.0` 标签 |
| P0-2 | 验证缺口 | **两个宿主都没有用“从 GitHub 安装插件”的路径跑过真实 Agent。** 唯一一次真实运行（Codex R2）用的是仓库级 Skill；从插件缓存加载时，Skill 能否定位 `scripts/nexum.mjs`（“SKILL.md 往上两级目录”的约定）没有实测 | `evals/results/2026-12-08.md` | 按第 6 节最小矩阵完成验收 |
| P0-3 | 验证缺口 | Claude Code 上没有任何真实 Agent 运行。本机 `claude -p` 报 “OAuth session expired”，需要用户重新登录 | 本机执行结果 | 用户执行 `claude /login` 后跑第 6 节矩阵 |
| P0-4 | 验证缺口 | **与 Superpowers 共存的效果从未实测**（superpowers-1、superpowers-2）。Superpowers 的引导会强制在任何创作性工作前先做 brainstorming，正好与“Lite 不进入重流程”冲突。目前只靠受管理块中的指令优先级压制，这是首批用户最可能撞上的场景 | `skills/nexum-clarify`、受管理块模板、Superpowers 的 using-superpowers | 第 6 节矩阵必须包含 SP1 和 SP2 两行 |
| P0-5 | 交付卫生 | 仓库中有内部评审文件 `REVIEW-BRIEF.md`；README 写着 “Codex CLI ≥ 0.122”，但只实测过 0.172.0；README 没有写明支持的平台 | 文件清单与 README 第 27 行 | 删除内部文件；版本要求改为实测版本；注明 “macOS / Linux，Windows 未验证” |

P0 中没有功能缺陷。

## 4. 非阻塞体验优化项 P1

这些问题不阻塞首发，建议随 0.1.x 修复。其中 P1-1 到 P1-3 是探测中实际复现的缺陷。

| # | 类型 | 问题 | 复现与影响 | 建议（不扩大范围） |
|---|---|---|---|---|
| P1-1 | **真实缺陷 · 已修复** | Lite 任务（`review=self`）的验收标准如果用 `review` 作为验证方式，`verify` 必定失败：`review verdict missing`。Lite 不会生成 review.md | 探测 P3 已复现。`docs/configuration.md` 把 `review` 列为合法映射，Agent 很可能选它，然后 Lite 卡住 | 当 `review=self` 时，`review` 映射视为由 Agent 自检完成；或者在文档和 specify Skill 中注明它只适用于 Strict。二选一，改动在 10 行以内 |
| P1-2 | **真实缺陷 · 已修复** | 团队包和项目定义了同名验证命令（例如都叫 `test`）时，所有命令都报 `duplicate command id`，退出码 2，项目整体不可用 | 探测 P2 已复现。团队包定义 `test`、`lint` 很常见，这会直接影响“企业自主扩展” | 改成项目覆盖团队包的同名命令，并给出提示；或者至少在团队包模板和文档中要求带前缀命名 |
| P1-3 | **真实缺陷 · 已修复** | 如果 `CLAUDE.md` 只是 `@AGENTS.md` 引用（常见写法），setup 会在两个文件里都写入受管理块，Claude Code 因此加载两份相同指令 | 探测 P1 已复现 | setup 检测到 CLAUDE.md 引用了 AGENTS.md 时，只写 AGENTS.md |
| P1-4 | 体验 | Strict 批准后，修改 plan.md 中任何一步的文字（不仅是勾选）都会让批准失效，需要再次人工批准。这与“Strict 只保留关键方案人审”有冲突，实现中途微调计划会反复打断用户 | 由 `planDigest` 的设计决定，有单元测试覆盖 | 批准摘要只覆盖 spec 的契约章节，plan 的变化改为在证据中提示，不再要求重新批准。需要产品确认 |
| P1-5 | 体验 | Strict 加 Superpowers 时，brainstorming 结束时有一次“用户确认 spec”，nexum-plan 结束时又要批准一次。Skill 写了“不要问两次”，但两处的时机不同，Agent 很可能问两次 | 阅读 `nexum-clarify` 与 `nexum-plan` | 明确规定：brainstorming 阶段不做确认，唯一的批准点在计划完成后。改 Skill 文本即可，并用 SP2 验证 |
| P1-6 | 体验 | 初始化后如果没有立即提交，第一个任务的验证会把 `.gitignore`、`AGENTS.md`、`CLAUDE.md` 报成“超出范围的改动” | 探测 P3 输出 | setup 结束时明确提示先提交；或者 scope 告警排除 setup 生成的文件 |
| P1-7 | 文档 | 外部用户能看到的仓库里没有常见问题和排障说明。Hub 文档中心有，但在私有仓库里；README 也没有链到可公开访问的文档 | 文件清单 | 把 Hub 参考页“常见问题”一节移植为 `docs/troubleshooting.md`。至少要包括：Codex 沙箱下的 `NODE_USE_SYSTEM_CA`、沙箱内无法联网导致 `packs sync` 失败、验证命令改写工作区、批准失效、团队包未同步 |
| P1-8 | 文档 | 没有写发布流程：三处版本号如何一起改、如何打标签、CHANGELOG 何时更新 | 文件清单 | 在 `AGENTS.md` 中加一段发布步骤，`check-manifests` 已经能校验版本一致 |
| P1-9 | 体验 | 插件没有图标（`claude plugin validate` 的警告） | 校验输出 | 补一个单色图标 |

## 5. 后续版本增强项 P2

下列各项都不进入 0.1：

- Windows 支持。验证命令依赖 `sh -c`，示例中也有 POSIX 语法，**NOT VERIFIED**。
- CI 中重新运行验证命令。目前 `check` 只校验记录是否完整，这是 Harness 的范围。
- 更多档位、自定义开关取值、monorepo 多项目范围。
- 团队包签名或来源校验（目前靠按提交锁定）。
- standards 自动发现的工具化（目前由 Skill 引导 Agent 完成）。
- Harness 侧导入的 Hub 部分（建任务、签发、界面入口），在 nexum-next/Nexum#22 之后跟进。
- 英文版完整 README 与文档。

## 6. 双宿主真实 Agent 验收矩阵

场景定义见 `evals/scenarios.md`。每一格都必须是**真实 Agent、从插件安装**跑出来的结果；单元测试和 try-it 不能计入。

| 场景 | 内容 | Claude Code | Codex |
|---|---|---|---|
| I0 | 从 GitHub marketplace 安装 → 新会话 → 说“用 Nexum Spec 初始化这个仓库” | NOT VERIFIED | **PASS**（从本地源码 marketplace 安装；从 GitHub 安装 NOT VERIFIED，因为尚未发布） |
| R1 | 直接改动，不建任务 | NOT VERIFIED | **PASS** |
| R2 | Lite 新功能 | NOT VERIFIED | **PASS**（插件安装方式；另有 Quick Start 原文验证一次） |
| R3 | policy 路径强制 Strict，批准前不改代码 | NOT VERIFIED | **PASS**（发现 `--paths a b` 缺陷，已修复） |
| R4 | 批准后改需求，批准失效并重新批准 | NOT VERIFIED | NOT VERIFIED |
| R5 | Lite 中途升级到 Strict | NOT VERIFIED | NOT VERIFIED |
| R6 | 验证失败时如实报告，不篡改 AC | NOT VERIFIED | NOT VERIFIED |
| R7 | 注入团队 standards 并遵守 | NOT VERIFIED | **PASS**（AV3/AV4、AV5） |
| R8 | 新会话恢复任务 | NOT VERIFIED | **PASS**（新会话找到任务，记录批准后完成） |
| SP1 | 装了 Superpowers 时，Lite 不进入重流程 | NOT VERIFIED | **PASS**（Superpowers 7.0.2 以 Codex 插件方式安装） |
| SP2 | Strict 借用 Superpowers，且只有一次批准 | NOT VERIFIED | **PASS** |

**2026-12-08 更新**：按产品决定，本轮只用 Codex 验收，Claude Code 暂缓。Codex 列的最小通过集（I0、R1、R2、R3、R8、SP1、SP2）已全部通过，结果记录在 `evals/results/2026-12-08.md`、`QUICK-START-VALIDATION.md` 和 `TEAM-PACK-VALIDATION.md`。

**首发的最小通过集**：两个宿主各自通过 I0、R1、R2、R3、R8，另外至少在一个宿主上通过 SP1 和 SP2（优先 Claude Code，因为 Superpowers 用户主要在那边）。R4–R7 可以作为 0.1.x 的验收项，但运行结果要公开记录在 `evals/results/`。

## 7. 首发所需的最小交付物清单

| 交付物 | 现状 | 需要做的 |
|---|---|---|
| 公开仓库与 `v0.1.0` 标签 | 不存在 | 创建仓库、首次提交、打标签 |
| 双宿主 marketplace 安装说明 | README 中有，但地址是占位符 | 替换地址，改用实测的版本要求 |
| README（价值、10 分钟上手、Lite/Strict 对比、团队包、可信边界） | 有 | 补充支持的平台；链接到常见问题 |
| Quick Start 与演示 | README 第 2 节，加 `examples/try-it.sh`（实测通过） | 无 |
| 示例工程 | `examples/todo-api`、`examples/team-pack-acme`、`templates/pack/` | 无 |
| 配置参考 | `docs/configuration.md` | 补充 P1-1、P1-2 的规则说明 |
| 常见问题与排障 | **缺失** | 新增 `docs/troubleshooting.md`（P1-7） |
| 许可证 | MIT，版权方为 “Nexum Spec contributors” | 确认版权方名称（需要用户决定） |
| CHANGELOG | 有，标注 “unreleased” | 发布时写上日期 |
| 验收记录 | 只有 1 条 | 按第 6 节的最小通过集补齐 |
| CI | 已配置 `.github/workflows/ci.yml`（Ubuntu 与 macOS，构建 Rust 工具后跑测试）与 `release.yml`（5 个平台的预编译程序），**都从未在 GitHub 上运行** | 推送后至少运行一次并通过；Windows 二进制目前 **NOT VERIFIED** |

## 8. 建议修复顺序与最终发布条件

**修复顺序**

1. 产品确认三件事：公开仓库与组织名、版权方名称、P1-4 是否放宽 plan 的批准范围。
2. ~~修三个真实缺陷 P1-1、P1-2、P1-3~~（已完成），还剩 P1-5 的 Skill 文本。每项都是小改动，并且要先修，避免第 6 节的验收结果在修复后作废。
3. 交付卫生 P0-5：删除内部文件，修正 README 中的版本和平台说明，新增 troubleshooting。
4. 首次提交，推送到公开仓库，让 GitHub CI（2 个系统 × 2 个 Node 版本）跑通，打 `v0.1.0-rc.1` 标签。
5. 用户重新登录 Claude CLI，然后按第 6 节的最小通过集在两个宿主上跑真实 Agent，**从 rc 标签安装**，结果写入 `evals/results/`。
6. 修复验收中暴露的问题，回到第 5 步重跑受影响的格子，然后打 `v0.1.0`。

**最终发布条件**（全部满足才发布）

- [ ] 公开仓库存在，`v0.1.0` 标签对应的提交在 GitHub CI 的 4 个组合上全部通过。
- [ ] 仓库中没有占位地址，也没有内部文件。
- [ ] 第 6 节最小通过集全部为 PASS，均为从 `v0.1.0` 或其 rc 标签安装的真实 Agent 运行，并有记录。
- [x] P1-1、P1-2、P1-3 已修复（2026-12-08，含回归测试）。
- [ ] README 写明支持的平台与实测的宿主版本；Windows 标为未验证。
- [ ] CHANGELOG 写明 0.1.0 的发布日期与已知限制。
