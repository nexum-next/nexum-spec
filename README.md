# Nexum Spec

**为任意研发流（原生 Agent / Lite SDD 或 Superpowers / Full SDD）提供研发前企业 Context 注入（锁定版本的团队规约与不变量）与研发后确定性 Eval & 产物沉淀（便携探针、本地命令映射、防篡改交付证据）。**

- **Nexum Lite SDD** = `Nexum Context + Native Agent (native) + Nexum Eval & Artifacts`（零额外流程成本，保留原生 AI Coding 体验）
- **Nexum Full SDD** = `Nexum Context + Superpowers (superpowers) + Nexum Eval & Artifacts`（保留 Superpowers 完整工程流）

Nexum Spec 是 Codex 与 Claude Code 的插件，把研发流程控制权 100% 交给原生 Agent 或你的 SDD，消除双控制器冲突，提供极简免拼写触发体验与单一 Rust 二进制 Core：

| Skill | 触发方式（无需拼写 `nexum`） | 用途 |
|---|---|---|
| `lite` | Claude Code `/lite`（`/nexum-spec:lite`）· Codex `$lite` | 显式选择 **Lite SDD**：保留原生 Agent 工作流（不拉起 Superpowers）+ 企业 Context + 确定性 Eval。 |
| `full` | Claude Code `/full`（`/nexum-spec:full`）· Codex `$full` | 显式选择 **Full SDD**：注入企业 Context + 原生运行 Superpowers（设计、审批、计划、TDD、评审）+ 确定性 Eval。 |
| `spec` | Claude Code `/spec`（`/nexum-spec:spec`）· Codex `$spec` · 中文“按团队规约开发…” | **自动风险分流入口**：按 `policy.yaml` 自动在 Lite 与 Full 间路由，支持 `--mode lite\|full`。 |
| `grill-with-rule` | `/grill` · `$grill-with-rule` | 从现有工程提炼规约。核对来源、问清冲突和例外，经确认写成带 L0 `invariants:` 的团队资产草稿。 |

> **团队免拼写一键接入**：在业务仓库运行一次 `nexum init`（支持 `--claude` / `--codex` / `--all`），自动幂等配置 `.claude/settings.json` 生命周期 Hook 与 `AGENTS.md` 极简引导——此后研发同学直接与 Agent 正常对话即可无感获得 Context 注入与 Eval 沉淀，无需记忆任何命令。

核心能力（协议 v1）：

- **Context Engine（`nexum context`）**：无状态只读。按 `when.paths` 与 `when.keywords` 命中 `policy.yaml`，在预算内注入 L0 硬不变量、L1 规则/Skill 路径与 Eval 考卷清单，绝不注入流程控制指令；
- **Eval & Summary Engine（`nexum eval` / `nexum summary --markdown`）**：原生执行跨平台便携探针（`probes:`：`regex_forbid` / `regex_require`）与本仓映射检查（`.harness/config.yaml` `checks:`），将证据绑定到可忽略纯文档（`tree_ignore`）的代码树哈希，Fail-closed 校验过期/未绑定证据与独立评审闭环，支持带审批人与到期日的 `waivers`，一键输出 PR Markdown 证据卡片；
- **资产治理工具链（`nexum assets lint` / `nexum policy explain`）**：校验工程资产仓的 `policy.yaml`、探针正则、规则/Skill 引用与 L0 长度预算，预览路径/关键词命中的策略与检查；
- **即插即用模板**：提供 [GitHub Actions PR 证据卡片模板](templates/github-actions/nexum-eval.yml) 与 [Claude Code Hook 模板](templates/hooks/claude-code-hooks.json)；
- **只引导、不阻断**：`check` 永不阻断（D3）；需要强制审批门禁、受保护 CI 与多租户治理时，在同一批仓库上启用 Nexum Coding Harness，`.harness/tasks/<id>/` 任务数据原样可读。

> English summary: Nexum Spec is a Codex / Claude Code plugin providing **Enterprise Context**
> (`nexum context`) and **Deterministic Eval** (`nexum eval`, `nexum summary --markdown`) while
> leaving 100% of workflow control to your SDD (Superpowers, Lite, or native workflow). It pins
> team engineering assets at a Git commit, runs portable probes and repo-mapped checks, binds
> append-only evidence under `.harness/` to a scoped Git content tree, and ships as one Rust
> binary with no runtime required.

## 快速开始

**1. 选择你的客户端，在终端依次执行两行命令。**

需要 Git。发布标签包含 macOS、Linux 和 Windows 的预编译程序，无需安装 Rust 或手动下载 ZIP。

**Codex CLI**

```bash
codex plugin marketplace add nexum-next/nexum-spec --ref v0.3.3
codex plugin add nexum-spec@nexum-spec
```

**Claude Code**

```bash
claude plugin marketplace add https://github.com/nexum-next/nexum-spec.git#v0.3.3
claude plugin install nexum-spec@nexum-spec
```

安装后新建会话。已有本地市场或需要离线安装时，见[快速开始](docs/quick-start.md#install)。

**2. 在业务仓库里直接提需求**

> 用 Nexum Spec 做：充值回调幂等改造——同一笔交易重复回调只入账一次。

Agent 会在研发前通过 `nexum context` 注入命中的团队不变量与领域 Skill，按原生工作流（Lite SDD）或 Superpowers（Full SDD）自主完成研发与验证，最后通过 `nexum eval` 将实际产生的文档、检查结果与防篡改代码树证据沉淀到 `.harness/tasks/<id>/output.yaml`。不需要任何项目配置即可上手。

**3.（可选）接入团队工程资产**

多仓团队可以在开发机和 CI 上统一下发一份[用户级配置](docs/configuration.md)。例如，在 `~/.config/nexum-spec/config.yaml` 中按 Git 组织指定规约仓。

```yaml
version: 1
profiles:
  - name: acme
    match:
      repositories: ["github.com/acme/**"]
    engineering:
      repository: git@github.com:acme/team-engineering.git
      ref: stable
```

替换为自己的组织、规约仓和已存在的分支或标签。匹配的业务仓会自动拉取规约，无需逐仓配置。项目可以在 `.harness/config.yaml` 单独指定来源。没有匹配或显式来源时使用内置 [Starter Pack](starter-pack/)。

## 写进 Git 的内容

```
.harness/
├── config.yaml                 # 可选：团队工程资产来源
├── .gitignore                  # 忽略 local/
└── tasks/<任务 ID>/
    ├── input.yaml              # 初始输入：需求标题、参与仓库与基线、资产 commit、所选 SDD
    ├── artifacts/              # Lite 的 spec 等产物
    ├── runs/<run>.jsonl        # 事件：唯一的权威来源
    └── output.yaml             # 收口时由事件生成：交付状态、产物索引、验证结果
```

源码、命令原始输出、对话内容和凭据不会写进任务数据。详见 [隐私说明](docs/privacy.md)。

## 文档

- [快速开始](docs/quick-start.md)
- [团队工程资产与 SDD](docs/engineering-assets.md) · [Policy（policy.yaml 草案）](docs/policy.md)
- [配置参考](docs/configuration.md)
- [Core 协议](docs/protocol.md) 与 [JSON Schemas](contracts/)；Agent 只需 `nexum context` 与 `nexum eval` 两个命令（同时兼容 `nexum summary` / `nexum assets lint` / `nexum policy explain`、`nexum task` 动词与 12 条 JSON 协议命令）
- [真实对照评测案例](examples/cases/)（含 [第 4 轮 Context + Eval 3×3 评测](examples/cases/invoice-lifecycle-context-eval/)）
- [GitHub Actions PR 卡片模板](templates/github-actions/nexum-eval.yml) · [Claude Code Hook 模板](templates/hooks/claude-code-hooks.json)
- [与 Nexum Coding Harness 的关系](docs/harness-mapping.md)
- [版本与兼容策略](docs/compatibility.md) · [隐私说明](docs/privacy.md)
- [常见问题与排障](docs/troubleshooting.md)
- [技术设计](docs/design/starter-kit-technical-design.html) · [决策记录](docs/decisions/)

## 开发

```bash
cargo build --release --manifest-path cli/Cargo.toml   # 构建 Core（Rust）
cargo test --manifest-path cli/Cargo.toml              # Core 单元测试与 YAML/glob 向量
npm test                                               # 黑盒验收测试（需要 Node.js，仅开发时）
node scripts/dev/check-manifests.mjs                   # 插件清单与 Skill frontmatter
bash examples/try-it.sh                                # 端到端演示
```

许可证：MIT。
