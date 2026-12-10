# Case 01 · Lite：新增一个接口

**目标**：验证一个目标明确、影响范围小的改动，在 Nexum Spec 下能否从一句需求自主完成：spec 精简、没有人工确认、产物统一。同时与原生 Codex 做对照。

## 原始需求（两组完全相同）

> 新增接口 PATCH /todos/:id，请求体为 {"done": true|false}，用来更新待办的完成状态，返回 200 和更新后的待办；待办不存在时返回 404。

## 执行前基线

| | 原生 Codex | Nexum Spec |
|---|---|---|
| 代码 | `examples/todo-api`，一个提交 | 同左 |
| 团队资产 | 参考团队包的 rules、standards、skills 作为普通文档放在 `docs/engineering-standards/`，`AGENTS.md` 提示 Agent 阅读并遵守 | Nexum Spec 初始化，并接入 `examples/team-pack-acme`（`v1.0.0`，按提交锁定） |
| Agent | Codex CLI 0.172.0，同一模型、同一推理强度，全新的 `CODEX_HOME`，`workspace-write` | 同左，另装 nexum-spec 0.1.0 插件 |

## 结果

| 指标 | 原生 Codex | Nexum Spec（Lite） |
|---|---|---|
| 人工介入 | 0 | 0 |
| Agent 运行时间 | 1 分 18 秒 | 3 分 39 秒 |
| Token | 27,262 | 44,704 |
| 隐藏验收（需求 3 条 + 团队标准 2 条） | 5 / 5 | 5 / 5 |
| 新增测试 | 3 | 6 |
| 代码改动 | 4 个文件 +83 / −2 | 4 个文件 +151 / −6 |
| 任务产物 | 无 | `task/`：spec.md（6 条验收标准）、contract.json（注入了 `acme:api/error-format`、`acme:testing/ac-naming`）、evidence.json（no-console、lint、test 全部通过，6 条验收标准逐条通过） |

隐藏验收测试见 `../harness/hidden/c01.*.test.mjs`，Agent 看不到这些测试。两组的结果都在各自目录的 `hidden-acceptance.txt` 里。

![Lite 一次完成](screenshots/01-lite-one-turn.png)

## 目录

| 路径 | 内容 |
|---|---|
| `native/`、`nexum/` | `transcript.md` 交互记录（用户消息与 Agent 最终回复原文），`logs/` 完整日志（已脱敏），`code.diff` 代码变更，`hidden-acceptance.txt` 验收结果 |
| `nexum/task/` | Nexum Spec 生成的任务产物，未经编辑 |
| `screenshots/` | 根据真实日志渲染的关键过程截图 |

## 复盘

- **轻量达到了吗？** 达到了。一句需求，Agent 自己判断走 Lite，写了半页 spec、实现、验证、关闭任务，全程没有向用户提问。
- **代价**：比原生多花约 2.3 分钟、多用约 64% 的 Token。多出来的部分主要是读 Skill、写 spec、注入标准、运行验证，以及多写了 3 个测试。
- **正确性**：在“团队标准已作为文档放进仓库、并有 AGENTS.md 指引”的前提下，原生 Codex 同样遵守了错误格式标准，隐藏验收与 Nexum 组一样全部通过。**这个案例里，Nexum Spec 没有带来正确性优势。**
- **Nexum Spec 多给了什么**：一份可评审的任务契约，以及与代码版本绑定的验证记录（哪些命令跑过、每条验收标准怎么验证），并记录了用到的团队标准版本。这些产物是给评审者和后续维护者看的，对完成这一个任务本身没有帮助。

## 适用边界

- 原生组的基线比较强：团队标准就在仓库里，并且有明确的指引。标准不在仓库、或者没有指引时的情况本案例**没有测试**。
- 只跑了一次，Agent 的输出每次运行都会有差异。时间和 Token 只能作为量级参考，不是统计结论。
