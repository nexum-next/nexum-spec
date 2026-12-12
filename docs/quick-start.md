# 快速开始

在一个已有的业务仓库里，用 Codex 或 Claude Code 完成第一次 Nexum Spec 任务。全程用自然语言和 Agent 对话。

## 1. 准备

| 需要 | 说明 |
|---|---|
| Coding Agent | Codex CLI（支持 `codex plugin`，实测 0.172.0），或 Claude Code |
| 运行环境 | `git`。插件自带预编译的 Core，不需要 Node.js 或其他运行时。验证命令在 Unix 上通过 `$SHELL`/`sh` 执行，Windows 原生环境通过 `cmd /C`（或 Git Bash/WSL）执行 |
| 插件 | 从 [Releases](https://github.com/nexum-next/nexum-spec/releases) 下载 `nexum-spec-vX.Y.Z.zip` 后解压，或检出同版本标签。两者均包含 macOS、Linux 和 Windows 的 Core。使用源码分支时先运行 `cargo build --release --manifest-path cli/Cargo.toml` |
| 业务仓库 | 任意 git 仓库，最好已有可运行的测试命令 |

## 2. 安装

将下面的 `/path/to/nexum-spec` 替换为解压或检出的目录。发布页提供 ZIP 的 SHA-256 校验文件。

```bash
# Codex
codex plugin marketplace add "/path/to/nexum-spec"
codex plugin add nexum-spec@nexum-spec

# Claude Code
claude plugin marketplace add "/path/to/nexum-spec"
claude plugin install nexum-spec@nexum-spec
```

重新打开 Agent 会话。Codex 中可用 `$spec` 和 `$grill-with-rule`，Claude Code 中可用 `/nexum-spec:spec` 和 `/nexum-spec:grill-with-rule`。也可以直接描述任务。

卸载使用 `codex plugin remove nexum-spec@nexum-spec` 或 `claude plugin uninstall nexum-spec@nexum-spec`。

## 3. 第一个任务（无需任何配置）

在业务仓库里打开 Agent。也可以在 Bash 中用[练习脚本](../examples/account-callback/make-backend.sh)创建示例，请传入一个新的临时目录。然后说：

> 用 Nexum Spec 做：充值回调幂等改造——同一笔交易（同一个 txId）重复回调时只入账一次，并返回第一次的结果。代码在 src/payments/callback.js。

Agent 会：

1. 识别当前仓库和要改的文件，列出可用的 SDD（没有团队资产时是插件自带的 **Lite**）。改动涉及资金时，Policy 会提示"该路径在 Harness 中需要审批、需要通过重复回调检查，团队要求 Superpowers"，Agent 一开始就选 Superpowers；没装 Superpowers 时，它会停下来告诉你怎么安装；
2. 在 `.harness/tasks/<任务 ID>/` 创建任务，读取基础规约、Policy 和适用的团队规则；
3. Agent 写并登记 spec（Lite 的一页 spec，或 Superpowers 的设计文档），其中逐条写出适用的团队规则由哪条验收标准保证。涉及资金等需确认的场景，Agent 在改代码前把设计给你确认，得到决定后先记录失败的测试，再实现，最后由评审 Agent 对照 spec 和团队规则评审；
4. 让 Core 运行验证命令，记录每项检查的结果和对应的代码版本；失败就修正后重新验证；
5. 收口：生成 `output.yaml`，报告每条验收标准的证据和未验证的部分。

然后像平时一样提交：代码和 `.harness/tasks/<任务 ID>/` 一起进 PR。

## 4. 换宿主继续、重试

在另一个宿主（或另一台机器拉取分支后）说"继续任务 <任务 ID>"。Core 会保留之前的 Run（包括失败的验证），开一个新 Run 并记录 `retry_of`，Agent 从上次停下的地方继续。

## 5. 多仓任务

前后端两个仓库都在当前会话里可见时（Codex：`codex --add-dir ../frontend`；Claude Code：`/add-dir ../frontend`），Agent 会推荐一个主仓并请你确认。任务记录只写在主仓；各仓各自提交、各自开 PR。主仓先合入时，之后对 Agent 说"补录前端 PR 已合入"，它会在主仓开一个只更新任务数据的分支。

## 6. 接入团队工程资产（可选）

> 用 Nexum Spec 接入团队规约：git@github.com:acme/team-engineering.git，跟随 v1.0.0

Agent 先校验来源、展示将要写入的 `.harness/config.yaml`，你同意后才写入；这个文件请走正常 PR 评审——它声明的来源被视为可信。团队还没有资产仓库时，从 [`starter-pack/`](../starter-pack/) 派生一个，见 [团队工程资产与 SDD](engineering-assets.md)。

之后每个任务开始时会解析 `ref` 并记录确切的 commit。继续一个任务时，如果团队规约已经更新（或来源地址变了），Agent 会停下来问你：沿用任务记录的版本，还是更新。

## 7. 把已有规约整理成团队资产

> 用 grill-with-rule 从支付回调文档、代码和测试里提炼一条幂等规约，先列出处、冲突和建议。

确认适用范围和行为后，让 Agent 将草稿写到团队资产仓库。评审后，再用 `spec` 跑一个会命中这条规约的任务，核对资产 commit 和对应验证。见 [工程资产与 SDD](engineering-assets.md)。

## 8. 在 CI 里查看任务数据

```bash
/path/to/nexum-spec/bin/nexum check --json '{"version":1}'
```

`check` 只出报告（缺失的事件、过期的 output、Policy 提示），总是以 0 退出（除非工具本身出错）。合入门禁请使用 Nexum Coding Harness。
