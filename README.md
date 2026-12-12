# Nexum Spec

**在已打开的工程里，为一次研发任务装配团队规约和所选的研发方法（SDD），把产物、验证证据和关键过程写回 Git。**

Nexum Spec 是 Codex 与 Claude Code 的插件，提供两个 Skill。

| Skill | 用途 |
|---|---|
| `grill-with-rule` | 从现有工程提炼规约。核对来源、问清冲突和例外，经确认写成团队资产草稿。 |
| `spec` | 用团队规约和选定的研发方法完成任务，记录可追溯的验证证据。也可接入团队资产。 |

用 `spec` 做研发任务时，插件负责：

- **装配**：读取团队工程资产仓库（规约 `rules/`、专业 Skills、SDD、Policy），每个任务记录所用的确切 commit；
- **两种研发方法**：默认用官方 **Lite**（半页 spec、测试先行、不设审批关卡）；资金、鉴权、数据迁移、对外接口等高风险改动用 **Superpowers**（从宿主的官方插件市场安装，Nexum 不打包、不改写它，只负责路由和记录）。团队也可以在资产仓库里写自己的 SDD。无论用哪种方法，spec 都要逐条写出适用的团队规则，评审对照规则原文；
- **记录事实**：产物、用户的确认、验证结果（命令、CI、人工、Agent 自述分开标记）、各仓交付状态，都以事件写入 `.harness/tasks/<任务>/runs/*.jsonl`，随 PR 提交；
- **多仓**：前后端等多个仓库的一次任务，只在你确认的主仓记录，各仓各自交付，主仓归集，晚合入的仓库可以补录；
- **只引导、不阻断**：Policy 给出提示，`check` 只出报告。需要审批门禁、受保护 CI 和合入控制时，在同一批仓库上启用 Nexum Coding Harness，任务数据原样可用。

> English summary: Nexum Spec is a Codex / Claude Code plugin. For each task it assembles the
> team's engineering assets (rules, skills, SDDs, policy) at a recorded commit, lets the agent
> follow the chosen SDD (Lite by default, team or third-party SDDs welcome), and records
> artifacts, verification evidence and per-repository delivery as append-only events under
> `.harness/` in Git. It guides and records; enforcement belongs to Nexum Coding Harness. One
> Rust binary, no Node.js or other runtime required.

## 快速开始

完整步骤见 **[快速开始](docs/quick-start.md)**。

**1. 安装插件**（只需要 `git`；发布标签自带 macOS、Linux 与 Windows 的预编译程序）

从 [GitHub Releases](https://github.com/nexum-next/nexum-spec/releases) 下载并解压 `nexum-spec-vX.Y.Z.zip`，或克隆后检出对应标签。拥有仓库访问权限的成员可以使用 GitHub 下载。下文用 `/path/to/nexum-spec` 表示解压或检出的目录。

```bash
# Codex（实测 Codex CLI 0.172.0）
codex plugin marketplace add "/path/to/nexum-spec"
codex plugin add nexum-spec@nexum-spec

# Claude Code
claude plugin marketplace add "/path/to/nexum-spec"
claude plugin install nexum-spec@nexum-spec
```

装好后重新打开 Agent 会话。

**2. 在业务仓库里直接提需求**

> 用 Nexum Spec 做：充值回调幂等改造——同一笔交易重复回调只入账一次。

Agent 会识别仓库、选用 SDD（默认 Lite）、写一页 spec、实现、运行验证，最后生成 `output.yaml` 并告诉你每条验收标准的证据。不需要任何项目配置。

**3.（可选）接入团队工程资产**

> 用 Nexum Spec 接入我们的团队规约：git@github.com:acme/team-engineering.git，跟随 v1.0.0

确认后，`spec` 会写入 `.harness/config.yaml`。团队还没有资产仓库时，可以从 [Engineering Starter Pack](starter-pack/) 派生一个，然后用 `grill-with-rule` 补入自己的规约。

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
- [Core 协议](docs/protocol.md) 与 [JSON Schemas](contracts/)；Agent 只用 `nexum task start | decide | verify | done` 五个动词命令（见协议文档的 Agent verbs 一节）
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
