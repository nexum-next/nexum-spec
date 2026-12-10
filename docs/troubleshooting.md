# Troubleshooting / 常见问题

The internal tool is `<plugin>/bin/nexum` (`bin\nexum.cmd` on Windows). Agents run it for you; you can also
run it yourself to diagnose. Exit codes: `0` ok · `1` verification failed or `check` found
errors · `2` usage or configuration error · `3` refused by a process rule.

| 现象 | 原因与处理 |
|---|---|
| 安装后 Agent 没有使用插件 | 安装后要重新打开 Agent 会话。也可以直接说“用 Nexum Spec 做……” |
| `approval required before implementation` | Strict 任务还没批准，或者批准后 spec 的契约章节（目标、范围、非目标、验收标准、设计与决策、风险与回退）改过。请 Agent 展示当前方案，你确认后重新批准。只调整 plan.md 的步骤不需要重新批准 |
| 标记 done 被拒绝 | 最近一次验证没有通过，或者验证之后代码、spec 契约章节又改过。重新验证即可 |
| verify 失败：`changes touch paths that require at least strict` / `knobs below policy floor` | 任务实际改到了 policy 管辖的路径。让 Agent 把任务升到要求的档位，补齐 spec 和计划，再获得批准 |
| verify 失败：`the working tree changed while verification was running` | 某个验证命令会写文件，比如自动格式化或更新快照。改用只检查的命令，例如 `prettier --check`、`eslint`（不带 `--fix`） |
| verify 失败：`spec references unknown command cmd:<id>` | spec 引用了 `.nexum/project.yaml` 和团队包里都没有的命令 id。补上命令定义，或改正引用 |
| `duplicate command id "<id>"` | 两个团队包定义了同一个命令 id。在 `.nexum/project.yaml` 里定义同 id 的命令即可覆盖二者；团队包要求必跑的命令，覆盖后仍然必跑 |
| 第一个任务报 `changed files outside declared scope: .gitignore, AGENTS.md, CLAUDE.md` | 初始化生成的文件还没提交。先提交它们 |
| `pack <id>: not checked out (run packs sync)` | 新克隆或 CI 环境还没同步团队包。先运行 `packs sync`，再运行 `check` |
| 同步团队包时提示 `skills not installed in .agents/skills: permission denied` | Codex 的 `workspace-write` 沙箱禁止写入 `.agents/`。团队包本身已经同步并锁定，规则和规范可以正常使用，只有给 Codex 安装的团队 Skill 还缺。请允许 Codex 提权重新同步，或者在普通终端里对仓库再同步一次，然后重新打开 Codex 会话 |
| `packs sync` 在 Codex 中失败：无法访问远程仓库 | Codex 的 `workspace-write` 沙箱默认不能联网。在普通终端里同步，或者允许 Codex 提权执行这一步 |
| `injected standard … changed since injection` | 团队规范在任务开始后被修改。确认这个任务要不要按新规范复核 |
| 验证在 Codex 沙箱里失败，本机终端正常 | 沙箱限制了部分系统能力。例如设置了 `NODE_USE_SYSTEM_CA` 时，Node 要读系统钥匙串，会被沙箱拒绝。可以在命令里取消这个变量，或者放宽沙箱权限 |
| `<path> is not a git repository` | Nexum Spec 用 git 把证据绑定到具体代码版本。先 `git init` 并做一次提交 |
| Windows | 尚未验证。验证命令通过 `sh -c` 执行，需要 POSIX shell（例如 Git Bash 或 WSL） |

还没解决？运行 `<plugin>/bin/nexum check --json`，并把输出附到 issue 里。
