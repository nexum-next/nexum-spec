# 配置参考

## 多仓共用规约

从 v0.3.3 开始，管理员可以在开发机和 CI 下发同一份配置。Codex 和 Claude Code 共用 Core 的解析逻辑。首次运行前，确认终端和 Agent 都有读取团队资产仓的 Git 权限。

将以下示例保存在 `~/.config/nexum-spec/config.yaml`，替换示例地址和版本。设置了绝对路径 `XDG_CONFIG_HOME` 时，Core 只读 `$XDG_CONFIG_HOME/nexum-spec/config.yaml`。没有 `HOME` 时使用 Windows 的 `USERPROFILE`。文件放在插件安装目录外，插件升级后继续生效。

```yaml
version: 1
profiles:
  - name: business
    match:
      repositories:
        - "gitlab.example.com/business/**"
        - "github.com/acme/orders"
    engineering:
      repository: git@gitlab.example.com:ai/engineering.git
      ref: stable
```

- 只匹配当前仓库的 `origin`。支持 HTTPS、SSH 和 `git@host:org/repo.git`，忽略主机名大小写和末尾的 `.git`。路径大小写和显式端口必须一致。没有网络型 `origin` 的仓库不继承。
- 主机和第一段组织名必须明确。`business/*` 只匹配直属仓库，`business/**` 也包含子组。可以配置多个团队。一个仓库同时命中两组配置时，请收窄范围后重试。
- 只继承 `engineering`。来源使用不含凭证的 Git 地址，单机试验也可使用绝对路径。任务会记录来源，请勿填写令牌或私密路径。匹配规则只负责选择规约。Git 权限、可信工作区和受保护的 CI 仍由团队管理。
- 跟随受保护的分支可集中更新规约。新任务解析并记录当次提交。回滚时在稳定分支回退变更。恢复旧任务遇到版本变化时，按提示选择沿用或更新。离线时可能使用缓存。

### 生效顺序

| 场景 | 采用的来源 |
|---|---|
| 指定 `--config` 或 `NEXUM_SPEC_CONFIG` | 沿用 v0.3.2 的完整外部项目配置，命令行优先。跳过仓库和用户默认值 |
| 常规调用 | 本机托管配置 `.harness/local/managed-config.yaml` → 项目 `.harness/config.yaml` → 匹配的用户级来源 → 内置 Starter Pack |

用户级文件使用 `profiles` 格式，由 Core 自动读取。请勿用 `NEXUM_SPEC_CONFIG` 指向它。项目中只有 `checks` 或 `waivers` 时仍然继承来源。项目显式指定的 `engineering` 整体生效。去掉它即可恢复继承。任务产物默认仍在 `.harness/tasks/`。

### 验证接入

从业务仓运行以下命令，将 `nexum` 替换为插件的 `bin/nexum` 路径。Windows 使用 `bin\nexum.cmd`。

```bash
nexum policy explain --paths src/payments/callback.js --json
```

检查 `result.engineering` 的 `repository`、`ref` 和 `commit`。另外选择一个未匹配且无项目来源的仓库，确认 `source` 为 `builtin`。CI 应核对实际提交号和任务记录，尤其是使用镜像地址或浅克隆时。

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
| `checks` | 项目专属的检查 ID 与命令映射 |
| `waivers` | 记录原因、审批人和到期日的例外 |

`setup` 只修改项目中的来源，不会将用户配置或本机托管配置写入项目。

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
