# 团队工程资产与 SDD

团队工程资产是一个普通的 Git 仓库。Nexum Spec 从中读取四类内容，彼此独立：

| 目录 / 文件 | 回答的问题 | 何时读取 |
|---|---|---|
| `rules/` | 代码必须满足什么（技术规约） | `rules/baseline.md` 每个任务开始时读；其余按改动涉及的领域读 |
| `skills/<name>/SKILL.md` | 怎样完成一类专业工作（如支付评审） | 改动涉及该领域时；宿主能发现 Skill 时按原生方式调用 |
| `sdd/<name>/SKILL.md` | 一次任务怎样推进（研发方法） | 任务选定的 SDD，从头到尾遵循 |
| `policy.md` / `policy.yaml` | 什么改动用什么方法、要什么验证 | 任务开始时；`policy.yaml` 的匹配结果作为提示 |

起点是插件自带的 [Engineering Starter Pack](../starter-pack/)：复制成团队自己的仓库，按 README 修改。

## 从已有工程提炼规约

用 `grill-with-rule` 阅读一个领域的规约、代码和测试。它先列出已有共识、出处和冲突，再询问会改变规则的决定。确认后，它会把草稿写到指定的团队资产仓库。单条规则写清适用范围、必须满足的行为和原因，适合验证时附上用例。

例如，支付回调的文档写了幂等，但测试只覆盖了重复请求的余额。可以先确认重复回调是否也必须返回第一次的响应，再把这一条写入 `rules/payment.md`，用同一交易 ID 调用两次验证。

本地草稿可以检查目录、格式和引用。团队评审并提交后，用 `spec` 跑命中的任务，核对 Core 解析的是新 commit、Agent 读到了规则，且验证结果覆盖了该行为。

## 版本

多个业务仓可按 Git 组织继承[用户级配置](configuration.md)的资产来源和 `ref`（分支、标签或 commit）。项目也可通过 `.harness/config.yaml` 单独指定来源。每个任务在开始时解析一次 `ref`，把得到的 commit 写进 `input.yaml`，之后一直沿用（D5）。不设项目级锁定：需要所有任务用同一版本时，把 `ref` 写成标签。

任务继续时，若来源地址变了，或 `ref` 现在指向另一个 commit，Core 会停下来，由用户选择沿用还是更新（D8）。资产按 commit 缓存在用户目录（`$NEXUM_SPEC_CACHE`，默认 `~/.cache/nexum-spec`），只读使用。

## 两种核心研发模式

- **Lite SDD（`native`，日常默认）**：`Nexum Context + 原生 Agent 流程 + Nexum Eval & Artifacts`。不额外强制写 Spec、TDD、计划文档或审批关卡，完全尊重宿主 Agent（Codex / Claude Code）的原生自主决策；仅在研发前按需精准注入基线与命中的领域规约，研发后按实际发生情况记录验证证据与产物（`.harness/`）。
- **Full SDD（`superpowers`，高风险/复杂需求）**：`Nexum Context + Superpowers + Nexum Eval & Artifacts`。用于出错代价高或难以撤销的改动（资金、鉴权、数据迁移、对外接口与持久化格式）。Superpowers 从宿主官方插件市场安装（Claude Code：`/plugin install superpowers@claude-plugins-official`；Codex：`/plugins` 搜索 superpowers），Nexum 不打包、不改写它的工作流。`policy.yaml` 写 `require.sdd: [superpowers]` 时，`nexum context` 会建议走 Superpowers；`nexum eval` 按实际 diff 中的 Superpowers 产物（或 `--sdd superpowers`）客观登记，不凭猜测虚报合规。

团队也可以在资产仓的 `sdd/<name>/SKILL.md` 下定义自己的专属 SDD，并在 `require.sdd` 里指定。无论采用哪种模式，`.harness/tasks/<id>/` 都遵循同一份协议 v1，未发生的环节不补造记录。

## 写一个自定义 SDD

`sdd/<name>/SKILL.md` 是一个自包含的研发方法：

```markdown
---
name: careful
description: 风险较高的改动：spec 与 plan 先给用户确认，测试先行，独立评审后再验证。
---

# Careful
1. 在任务的 artifacts 目录写 spec.md 和 plan.md，登记为产物。
2. 把方案给用户看；用户明确同意后记录确认（approval.recorded），再改代码。
3. 测试先行实现；运行 payment-review；逐条验证验收标准。
```

模板和辅助文件放在同一目录。SDD 不需要了解 Core：入口 Skill 负责把"写了产物""用户做了决定""运行了检查"映射成登记调用。好的 SDD 写清楚：何时停下来问用户、产物放哪里、每条验收标准如何验证。

`policy.md` 里写清楚何时推荐它，Agent 会据此建议；`sdd.selected` 事件记录是谁选的、为什么。

## 第三方 SDD

宿主里已安装的第三方方案（包括 Superpowers）通过它的明确入口使用：`source: third_party`，`entry` 为宿主入口（如 `superpowers:brainstorming`），`version` 仅在宿主能显示时填写，否则记为 `unknown`。产物保留在第三方方案的原生位置，登记时写仓库相对路径即可。插件不会改写第三方方案的行为。

## Policy

见 [Policy 文档](policy.md)。`policy.yaml` 目前是**草案格式**，等待评审。插件只据此提示，强制执行属于 Nexum Coding Harness。
