# Nexum Spec

**为任意 SDD（Superpowers、Lite 或模型原生研发流）提供企业级 Context（锁定版本的团队规约与不变量）与确定性 Eval（便携探针、本地命令映射、防篡改交付证据）。**

Nexum Spec 是 Codex 与 Claude Code 的插件，把研发流程控制权 100% 交给你的 SDD，消除双控制器冲突，提供两个 Skill 与单一 Rust 二进制 Core：

| Skill | 用途 |
|---|---|
| `grill-with-rule` | 从现有工程提炼规约。核对来源、问清冲突和例外，经确认写成带 L0 `invariants:` 的团队资产草稿。 |
| `spec` | 在任意 SDD 或原生工作流前后接入企业 Context（`nexum context`）与确定性 Eval（`nexum eval`），零侵入写出防篡改证据。 |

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
