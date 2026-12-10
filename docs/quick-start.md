# 快速开始

10 分钟内，在一个已有代码仓库里完成第一次 Spec Coding 任务。全程用自然语言和 Agent 对话，不需要学习新的命令行工具。

> 本文的每一步都用 Codex CLI 0.172.0 从干净环境按原文实际执行过，见 [QUICK-START-VALIDATION.md](../QUICK-START-VALIDATION.md)。
> Claude Code 的安装、启用和卸载命令已实测；在 Claude Code 中与 Agent 对话完成任务的部分**尚未实测（NOT VERIFIED）**。

## 1. 准备

| 需要 | 说明 |
|---|---|
| Coding Agent | Codex CLI（需支持 `codex plugin` 命令，实测 0.172.0），或 Claude Code（实测 2.1.332） |
| 运行环境 | `git`。插件自带预编译的内部工具，不需要 Node.js 或其他运行时 |
| 操作系统 | macOS、Linux。Windows 尚未验证 |
| 插件源码 | nexum-spec 某个发布标签（如 `v0.1.0`）的本地副本，`bin/` 下带有预编译程序；下文用 `/path/to/nexum-spec` 表示。用未发布的 main 分支时，先运行 `cargo build --release --manifest-path cli/Cargo.toml` |
| 一个代码仓库 | 任意 git 仓库，最好已有可运行的 lint 或测试命令 |

手边没有合适的仓库时，可以用插件自带的练习工程，它是一个很小的 Node HTTP 服务：

```bash
bash /path/to/nexum-spec/examples/quick-start/make-sandbox.sh ~/nexum-quick-start
cd ~/nexum-quick-start
```

下文的示例都基于这个练习工程。

## 2. 安装插件

**Codex**

```bash
codex plugin marketplace add /path/to/nexum-spec
codex plugin add nexum-spec@nexum-spec
```

**Claude Code**

```bash
claude plugin marketplace add /path/to/nexum-spec
claude plugin install nexum-spec@nexum-spec
```

在 Claude Code 会话里，也可以用 `/plugin marketplace add /path/to/nexum-spec` 和 `/plugin install nexum-spec@nexum-spec`。

装好后，在仓库目录里**重新打开** Agent 会话，新的 Skill 才会生效。

> 插件公开发布后，把 `/path/to/nexum-spec` 换成发布地址即可。发布地址的安装方式在发布前**尚未实测（NOT VERIFIED）**。

## 3. 初始化已有工程

在仓库里对 Agent 说：

> 用 Nexum Spec 初始化这个仓库

Agent 会先检查仓库，**列出计划写入的内容，等你确认**。练习工程上的实际回复：

> Nexum Spec 的初始化预检已完成，尚未写入文件。
> 初始化会创建 `.nexum/project.yaml`、`AGENTS.md` 和 `CLAUDE.md`，并在 `.gitignore` 中加入团队包缓存和生成技能的忽略规则。检测到的验证命令是 `npm run lint` 和 `npm test`。
> 按 `nexum-setup` 技能的流程，写入前需要你确认这两条命令。可以按检测结果写入吗？另外，仓库里有账单计算代码，我建议给 `src/billing/**` 加一条 Strict 规则。如果你希望一并启用，确认时告诉我即可。

确认即可，例如“确认，按你列出的计划写入”。Agent 建议的 policy 只有在你同意时才会加。命令不对就直接告诉它，例如“测试命令应该是 `pnpm test:unit`”。

初始化会生成或修改这些文件：

| 文件 | 内容 |
|---|---|
| `.nexum/project.yaml` | 验证命令、默认档位（lite）、团队包与 policy（初始为空） |
| `AGENTS.md`、`CLAUDE.md` | 追加一段由 `<!-- nexum-spec:begin -->` 和 `<!-- nexum-spec:end -->` 包围的说明，告诉 Agent 怎么使用 Nexum Spec。已有内容不会被改动；如果 `CLAUDE.md` 只是引用 `@AGENTS.md`，这段说明只写入 `AGENTS.md` |
| `.gitignore` | 忽略团队包检出目录和安装出来的团队 Skill |

`.nexum/project.yaml` 的关键部分：

```yaml
schema: nexum.project/v1
name: "app"
default_profile: lite
packs: []
commands:
  - id: lint
    run: "npm run lint"
    required: true
  - id: test
    run: "npm test"
    required: true
policy: []
```

**提交这些文件**，再开始第一个任务。团队成员拉取后共享同一份配置，第一个任务也不会把它们算成自己的改动。

```bash
git add -A && git commit -m "Adopt Nexum Spec"
```

## 4. 第一个 Lite 任务

对 Agent 说：

> 用 spec 做：GET /todos 支持 done=true 过滤

Agent 会自己完成下面这些事。你只需要回答它提出的阻塞性问题，通常没有问题：

1. **判断怎么做。** 这是一个局部改动，没有命中任何 policy，推荐 Lite。
2. **写半页 spec。** 写在 `.nexum/tasks/<日期>-<简称>/spec.md`，内容是目标、范围、带编号的验收标准，以及每条标准怎么验证。
3. **实现。** 测试名带上验收标准编号，方便追溯。
4. **验证。** 插件真实运行 `lint` 和 `test`，逐条核对验收标准，把结果写入 `evidence.json`。
5. **收尾。** 告诉你改了什么、每条验收标准的验证结果和证据位置。

练习工程上实际生成的 spec（节选）：

```markdown
## 验收标准 (Acceptance Criteria)
- AC-01: 列表同时包含已完成和未完成项时，`GET /todos?done=true` 返回 HTTP 200 与按原顺序排列的全部已完成项，不包含未完成项。
- AC-02: 没有已完成项时，`GET /todos?done=true` 返回 HTTP 200 和空 JSON 数组。
- AC-03: `GET /todos` 不传查询参数时，仍返回 HTTP 200 和原顺序的全部待办。
- AC-04: `GET /todos` 的查询中未指定 `done=true` 时（例如 `done=false`、`done=TRUE`、`done=` 或无关参数），返回 HTTP 200 和原顺序的全部待办。

## 验证方式 (Verification)
- AC-01: cmd:test, test:AC-01 GET todos returns only completed items in order
- AC-02: cmd:test, test:AC-02 GET todos returns an empty array when no items are completed
- AC-03: cmd:test, test:AC-03 GET todos without a query still returns all items
- AC-04: cmd:test, test:AC-04 GET todos ignores queries that do not enable the done filter
```

验证结果（Agent 运行时的实际输出）：

```
20261208-get-todos-done-true: PASS  (candidate 1fbcacf10c+dirty)
  ok   cmd:lint  (npm run lint, 130ms)
  ok   cmd:test  (npm test, 165ms)
  pass      AC-01
  pass      AC-02
  pass      AC-03
  pass      AC-04
```

完整的 spec、契约和验证记录见 [`examples/quick-start/expected/lite`](../examples/quick-start/expected/lite)。实测中，这个 Lite 任务从发出请求到完成用时约 2.5 分钟；从安装插件算起，到第一个 Lite 任务完成共约 3.5 分钟。整个过程 Agent 没有向用户提问。

验证之后如果代码又改了，任务不能直接标为完成，Agent 会重新验证。

## 5. 第一个 Strict 任务

涉及资金、数据、权限或难以回滚的改动用 Strict。直接说“用 Strict 做”：

> 用 Strict 做：账单支持 10% 折扣码，改 src/billing/invoice.mjs

团队用 policy 标记过的路径（例如 `src/billing/**`）会自动升到 Strict，你不说也会，见 [团队资产接入](team-pack-quick-start.md)。

Strict 与 Lite 的区别只在关键处多一道人审：

1. Agent 先深度澄清需求，说明备选方案和取舍，然后写完整的 spec（多出现状、设计与决策、风险与回退）和 `plan.md`。
2. **请你批准方案。** 在你明确同意之前，Agent 不会修改业务代码。
3. 你批准后，Agent 按计划测试先行地实现，由一个只读的独立 reviewer 检查，最后验证并收尾。

批准请求的实际样子（练习工程，Agent 写好 spec 和计划后的回复）：

> Strict 任务 `20261208-10` 已建好，规格和计划已通过 Nexum 检查，正等待你批准。`src/billing/invoice.mjs` 和测试尚未改动。
> 建议为 `invoiceTotal` 增加可选的第二个参数。精确匹配 `SAVE10` 时，正的整数分账单按整单打九折，应付金额四舍五入到分，例如 105 分折后为 95 分。不传码、码不匹配或小计不为正时，金额不变。
> 按 Nexum Strict 流程，请回复「批准」。收到后我会先写测试，再实现、独立评审并运行 `nexum verify`。

你回复“方案我同意，批准”即可。实测中，从发出请求到批准请求约 9 分钟，批准后到完成约 4 分钟：测试先行地实现，独立 reviewer 结论为 pass，5 条验收标准全部通过。批准会绑定当时 spec 里的目标、范围、验收标准、设计和风险：

- 之后如果这些内容改了，批准自动失效，Agent 会请你重新确认。
- 调整计划步骤**不需要**重新批准。

完整的 spec、计划、review、验证记录和最终代码见 [`examples/quick-start/expected/strict`](../examples/quick-start/expected/strict)。

同一个需求在接入团队包之后，Agent 会按团队的金额标准实现，例如未知折扣码要报错、折扣不能超过小计。这一差异见 [标准方案复用案例](../examples/cases/discount-code)。

> Strict 是流程约束，不是安全门禁。批准由 Agent 在你于对话中同意后记录，不是签名；验证在你的电脑上运行。需要可信审批和受保护 CI 时，请使用 Nexum Coding Harness。

## 6. 生成了什么

每个任务一个目录，和代码一起提交，评审时 spec 和证据就在同一个 PR 里：

```
.nexum/tasks/20261208-get-todos-done-true/
├── spec.md         任务契约：目标、范围、验收标准、验证方式
├── contract.json   档位与开关、命中的 policy、注入的团队规范、批准记录、状态历史
├── evidence.json   每次验证：命令与退出码、逐条验收结果、代码版本指纹
├── plan.md         仅 Strict
└── review.md       仅 Strict：独立 review 的结论
```

`contract.json` 和 `evidence.json` 由插件写入，不需要手工编辑。想知道仓库里有哪些任务、各自进行到哪一步，可以问 Agent “列出 Nexum Spec 任务”。

## 7. 接下来

- **任务中断了？** 新开一个会话，对 Agent 说“继续折扣码那个任务”，它会找到任务，从停下的地方接着做。
- **接入团队规约。** 把团队的规则、规范、Skill 和 policy 放进一个 git 仓库，见 [团队资产接入](team-pack-quick-start.md)。
- **小改动不想建任务？** 直接说“把 README 里的 recieve 改成 receive”。Agent 会确认没有命中 policy，然后直接改，不建任务。

## 8. 与 Superpowers 共存

不需要 Superpowers；装了也能一起用（Codex 上与 Superpowers 7.0.2 共存已实测）：

- Lite 任务不会被带进 Superpowers 的头脑风暴、计划编写、worktree 和 subagent 流程。
- Strict 任务可以借用 Superpowers 的头脑风暴和计划编写，但产物写在任务目录里，不写到 `docs/superpowers/`，并且只在计划完成后请你批准一次。

细节见 [与 Superpowers 共存](superpowers.md)。

## 9. 卸载

```bash
# Codex
codex plugin remove nexum-spec@nexum-spec
codex plugin marketplace remove nexum-spec

# Claude Code
claude plugin uninstall nexum-spec@nexum-spec
claude plugin marketplace remove nexum-spec
```

卸载插件不会删除仓库里的 `.nexum/` 和任务记录。不再使用时，删除 `.nexum/`，以及 `AGENTS.md`、`CLAUDE.md` 中 `nexum-spec:begin` 到 `nexum-spec:end` 之间的内容即可。

## 遇到问题

见 [常见问题](troubleshooting.md)。
