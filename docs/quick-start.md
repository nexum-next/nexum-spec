# 快速开始

在一个已有的业务仓库里，用 Codex 或 Claude Code 完成第一次 Nexum Spec 任务。全程用自然语言和 Agent 对话。

## 1. 准备

| 需要 | 说明 |
|---|---|
| Coding Agent | Codex CLI（支持 `codex plugin`，实测 0.172.0），或 Claude Code |
| 运行环境 | `git`。插件自带预编译的 Core，不需要 Node.js 或其他运行时。验证命令在 Unix 上通过 `$SHELL`/`sh` 执行，Windows 原生环境通过 `cmd /C`（或 Git Bash/WSL）执行 |
| 插件 | nexum-spec 的发布标签（`bin/` 下带有 macOS、Linux、Windows 的程序），下文用 `/path/to/nexum-spec` 表示。用未发布的 main 分支时先运行 `cargo build --release --manifest-path cli/Cargo.toml` |
| 业务仓库 | 任意 git 仓库，最好已有可运行的测试命令 |

## 2. 安装

```bash
# Codex
codex plugin marketplace add /path/to/nexum-spec
codex plugin add nexum-spec@nexum-spec

# Claude Code
claude plugin marketplace add /path/to/nexum-spec
claude plugin install nexum-spec@nexum-spec
```

重新打开 Agent 会话。卸载：`codex plugin remove nexum-spec@nexum-spec`，或 `claude plugin uninstall nexum-spec@nexum-spec`。

## 3. 第一个任务（无需任何配置）

在业务仓库里打开 Agent，说：

> 用 Nexum Spec 做：充值回调幂等改造——同一笔交易（同一个 txId）重复回调时只入账一次，并返回第一次的结果。代码在 src/payments/callback.js。

Agent 会：

1. 识别当前仓库，列出可用的 SDD（没有团队资产时是插件自带的 **Lite**），选定后告诉你一句理由；
2. 在 `.harness/tasks/<任务 ID>/` 创建任务，读取基础规约和 Policy。改动涉及资金时，Policy 会提示"该路径在 Harness 中需要审批、需要通过重复回调检查"——Lite 会在改代码前停下来，把方案给你确认；
3. 你确认后，写一页 spec（验收标准 AC-01…）、先写失败的测试、再实现；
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

## 7. 在 CI 里查看任务数据

```bash
/path/to/nexum-spec/bin/nexum check --json '{"version":1}'
```

`check` 只出报告（缺失的事件、过期的 output、Policy 提示），总是以 0 退出（除非工具本身出错）。合入门禁请使用 Nexum Coding Harness。
