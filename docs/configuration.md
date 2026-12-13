# 配置参考

## `.harness/config.yaml`（可选）

```yaml
version: 1
engineering:
  repository: git@github.com:acme/team-engineering.git   # Git URL 或路径（相对路径按本仓库根目录解析）
  ref: v1.0.0                                             # 分支、标签或 commit；省略时用来源的默认分支
```

| 字段 | 说明 |
|---|---|
| `version` | 必须为 `1` |
| `engineering.repository` | 团队工程资产来源。视为可信（D8）：这个文件应经过 PR 评审 |
| `engineering.ref` | 每个任务在开始时解析并记录 commit（D5） |

不支持其他字段：仓库清单、主仓、Workspace ID、本地路径都按任务决定，写在任务的 `input.yaml` 里。没有这个文件时，任务使用插件自带的 Starter Pack（`engineering.source: builtin`，以插件版本和目录摘要标识）。

Schema：[`contracts/config.schema.json`](../contracts/config.schema.json)。生成与校验使用 `spec` Skill 或 `nexum setup`。

## `.harness/.gitignore`

Core 会确保其中有 `/local/`。`.harness/local/` 只存放本机状态：任务写锁、验证命令的完整输出日志。

## 环境变量

| 变量 | 作用 |
|---|---|
| `NEXUM_SPEC_CACHE` | 工程资产缓存目录（默认 `$XDG_CACHE_HOME/nexum-spec`，否则 `~/.cache/nexum-spec`；Windows 为 `%LOCALAPPDATA%\nexum-spec`） |
| `NEXUM_SPEC_CONFIG` | 外部配置文件路径（等价于 `--config <file>`），只读覆盖仓库 `.harness/config.yaml` |
| `NEXUM_SPEC_STATE_DIR` | 外部任务状态目录（等价于 `--state-dir <dir>`），将 `tasks/`、`local/` 与会话锚点重定向到业务仓外部，不触碰业务仓 `.harness/` |
| `SHELL` | 验证命令用它执行（`$SHELL -c`）；未设置或为 fish 时 Unix 用 `sh -c`，Windows 原生环境回退到 `cmd /C` |
| `CI` | 验证命令运行时若未设置则为 `1`；`FORCE_COLOR=0` |
| `NEXUM_NOW` | 测试用：固定时间戳 |

## 任务文件

| 文件 | 写入者 | Schema |
|---|---|---|
| `tasks/<id>/input.yaml` | `prepare`（或 `convert`），只写一次 | [`input.schema.json`](../contracts/input.schema.json) |
| `tasks/<id>/runs/<run>.jsonl` | 每次 Core 调用追加 | [`event.schema.json`](../contracts/event.schema.json) |
| `tasks/<id>/output.yaml` | 只由 `finalize` 生成，可重建 | [`output.schema.json`](../contracts/output.schema.json) |
| `tasks/<id>/artifacts/` | Agent（按所选 SDD） | — |

不要手工编辑这些文件。出现合并冲突时，合并双方的 `runs/*.jsonl`，再运行 `finalize`（`rebuild: true`）。
