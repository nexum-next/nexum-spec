# 常见问题与排障

Core 是 `<plugin>/bin/nexum`（Windows：`bin\nexum.cmd`）。每次调用输出一个 JSON；`error.code` 与退出码见 [协议](protocol.md)。手工诊断：

```bash
<plugin>/bin/nexum check --json '{"version":1}'
<plugin>/bin/nexum discover --json '{"version":1}'
```

| 现象 | 原因与处理 |
|---|---|
| 安装后 Agent 没有使用插件 | 安装后重新打开会话。在 Codex 里使用 `$spec`，在 Claude Code 里使用 `/nexum-spec:spec`，或说“用 Nexum Spec 做……” |
| `no nexum binary for this platform` | 插件不是从发布标签安装的（main 分支不带二进制）。改用发布标签，或运行提示里的 `cargo build` 命令 |
| `confirmation_required` | 继续任务时团队规约的来源或版本变了（D8）。Agent 会请你选择沿用任务记录的版本还是更新；这是预期行为 |
| `locked` | 另一个会话正在写同一个任务。等它结束后重试；进程已退出的锁会被自动接管 |
| `legacy_task` | `.harness/tasks/<ID>/manifest.json` 是 Harness 旧格式任务，只读；新任务另行创建 |
| `several repositories take part … home_repo` | 多仓任务需要你确认主仓（任务记录写在主仓） |
| `repository … is not open here` | 参与仓库不在当前会话可见范围。Codex：`--add-dir`；Claude Code：`/add-dir`；或把路径告诉 Agent |
| `cannot fetch engineering assets` | 网络或权限问题（Codex 的 `workspace-write` 沙箱默认不能联网）。在普通终端里 `git ls-remote <来源>` 确认可读；已缓存的版本离线也能继续 |
| `output.yaml does not match the Run events` | 有人手工改了 `output.yaml`，或合并时两边都改了。运行 `finalize`（`rebuild: true`），以事件为准 |
| `check` 报 Policy 提示但没有阻断 | 设计如此（D3）。门禁请使用 Nexum Coding Harness |
| Windows | 通过 `bin\nexum.cmd`（cmd/PowerShell）或 `bin/nexum`（Git Bash/WSL）运行；未设置 `SHELL` 时验证命令默认使用 `cmd /C` |
| 仓库里还有 `.nexum/` | 0.1.0 内部试用格式。说"用 Nexum Spec 转换旧任务"，确认后转换；`.nexum/` 由你自行删除 |
