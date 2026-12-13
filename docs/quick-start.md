# 快速开始

在一个已有的业务仓库里，用 Codex 或 Claude Code 完成第一次 Nexum Spec 任务。全程用自然语言和 Agent 对话。

## 1. 准备

| 需要 | 说明 |
|---|---|
| Coding Agent | Codex CLI（支持 `codex plugin`，实测 0.172.0），或 Claude Code（实测 2.1.332） |
| 运行环境 | `git`。插件自带预编译的 Core，不需要 Node.js 或其他运行时。验证命令在 Unix 上通过 `$SHELL`/`sh` 执行，Windows 原生环境通过 `cmd /C`（或 Git Bash/WSL）执行 |
| 业务仓库 | 任意 git 仓库，最好已有可运行的测试命令 |

<a id="install"></a>
## 2. 安装

首次安装时按客户端选择一组命令。第一行从 GitHub 注册指定版本的市场，第二行安装插件。保留版本标签，`main` 没有预编译的 Core。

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

运行 `codex plugin list --marketplace nexum-spec` 或 `claude plugin list` 查看安装状态。已注册过同名市场时，先用 `codex plugin marketplace list` 或 `claude plugin marketplace list` 核对来源。要沿用现有版本，只运行对应的第二行。

### 使用本地目录安装（可选）

从 [GitHub Releases](https://github.com/nexum-next/nexum-spec/releases) 下载 `nexum-spec-vX.Y.Z.zip` 和同名的 `.sha256` 校验文件。校验并解压后，将下面的路径替换为包含 `.agents/`、`.claude-plugin/` 和 `bin/` 的插件根目录，例如 `/path/to/nexum-spec-v0.3.3`。请保留该目录供客户端读取。

使用源码分支时，先在仓库根目录运行 `cargo build --release --manifest-path cli/Cargo.toml`。

```bash
# Codex
codex plugin marketplace add "/path/to/nexum-spec"
codex plugin add nexum-spec@nexum-spec

# Claude Code
claude plugin marketplace add "/path/to/nexum-spec"
claude plugin install nexum-spec@nexum-spec
```

### 确认安装结果

重新打开 Agent 会话。Codex 中可用 `$spec` 和 `$grill-with-rule`，Claude Code 中可用 `/nexum-spec:spec` 和 `/nexum-spec:grill-with-rule`。也可以直接描述任务。

卸载使用 `codex plugin remove nexum-spec@nexum-spec` 或 `claude plugin uninstall nexum-spec@nexum-spec`。

## 3. 第一个任务（无需任何配置）

在业务仓库里打开 Agent。也可以在 Bash 中用[练习脚本](../examples/account-callback/make-backend.sh)创建示例，请传入一个新的临时目录。然后说：

> 用 Nexum Spec 做：充值回调幂等改造——同一笔交易（同一个 txId）重复回调时只入账一次，并返回第一次的结果。代码在 src/payments/callback.js。

Agent 会：

1. **开局加载 Context（`nexum context`）**：按预计改动路径或关键词精准匹配团队 `policy.yaml`，在预算内注入基线与命中领域的 L0 硬不变量、L1 规则/Skill 路径与 Eval 考卷清单（绝不倾倒无关领域规则，并在本地记录轻量会话锚点而不污染 Git）；
2. **由原生 Agent（Lite SDD）或 Superpowers（Full SDD）100% 掌控研发流**：按原生方式自主澄清、设计、编码、测试与评审，无需改写文档格式或额外填写合规表；
3. **收尾运行确定性 Eval（`nexum eval`）**：自动运行便携探针（`probes:`）、本仓映射检查（`.harness/config.yaml` `checks:`）或临时传入的 `--check` 命令，按真实起始 `base_commit` 增量登记实际产生的文档，将验证结果绑定到可忽略纯文档（`tree_ignore`）的 Git 内容树哈希，并生成 `.harness/tasks/<任务 ID>/output.yaml` 与诚实标注覆盖范围的 PR Markdown 证据卡片。

然后像平时一样提交：代码和 `.harness/tasks/<任务 ID>/` 一起进 PR。

## 4. 换宿主继续、重试

在另一个宿主（或另一台机器拉取分支后）说"继续任务 <任务 ID>"。Core 会保留之前的 Run（包括失败的验证），开一个新 Run 并记录 `retry_of`，Agent 从上次停下的地方继续。

## 5. 多仓任务

前后端两个仓库都在当前会话里可见时（Codex：`codex --add-dir ../frontend`；Claude Code：`/add-dir ../frontend`），Agent 会推荐一个主仓并请你确认。任务记录只写在主仓；各仓各自提交、各自开 PR。主仓先合入时，之后对 Agent 说"补录前端 PR 已合入"，它会在主仓开一个只更新任务数据的分支。

## 6. 接入团队工程资产（可选）

**多个仓库共用规约**。在开发机和 CI 各下发一份[用户级配置](configuration.md)，按 Git 主机和组织匹配。进入一个匹配的仓库，让 Agent 用 `policy explain` 展示当前资产来源和提交号，再到个人仓确认没有加载公司规约。没有项目配置也能继承。

**单个仓库指定版本**。在项目中对 Agent 说

> 用 Nexum Spec 接入团队规约：git@github.com:acme/team-engineering.git，跟随 v1.0.0

Agent 先校验来源、展示将要写入的 `.harness/config.yaml`，你同意后才写入；这个文件请走正常 PR 评审——它声明的来源被视为可信。团队还没有资产仓库时，从 [`starter-pack/`](../starter-pack/) 派生一个，见 [团队工程资产与 SDD](engineering-assets.md)。

之后每个任务开始时会解析 `ref` 并记录确切的 commit。继续一个任务时，如果团队规约已经更新（或来源地址变了），Agent 会停下来问你：沿用任务记录的版本，还是更新。

## 7. 把已有规约整理成团队资产

> 用 grill-with-rule 从支付回调文档、代码和测试里提炼一条幂等规约，先列出处、冲突和建议。

确认适用范围和行为后，让 Agent 将草稿写到团队资产仓库。评审后，再用 `spec` 跑一个会命中这条规约的任务，核对资产 commit 和对应验证。见 [工程资产与 SDD](engineering-assets.md)。

## 8. 在 CI 里校验任务数据与输出 PR 证据卡片

```bash
# 只读核查（D3：永不阻断，总以 0 退出）
/path/to/nexum-spec/bin/nexum check --json '{"version":1}'

# 输出 PR Markdown 证据卡片
/path/to/nexum-spec/bin/nexum summary --markdown

# 在 CI 中执行严格门禁（失败或存在告警时退出码 1）
/path/to/nexum-spec/bin/nexum eval --strict --markdown

# 工程资产仓 CI 校验 & 本地预览策略命中
/path/to/nexum-spec/bin/nexum assets lint
/path/to/nexum-spec/bin/nexum policy explain --paths src/billing/lifecycle.mjs
```

也可直接复用内置模板 [`.github/workflows/nexum-eval.yml`](../templates/github-actions/nexum-eval.yml) 与 [Claude Code Hook 模板](../templates/hooks/claude-code-hooks.json)。企业级审批门禁与受保护合入控制请使用 Nexum Coding Harness。
