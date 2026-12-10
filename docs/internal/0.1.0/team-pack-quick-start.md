# 团队资产接入指南（Team Pack）

团队包是一个普通的 git 仓库，用来存放团队的规则、规范、Skill 和风险策略。项目引用它的某个版本，Nexum Spec 负责把内容交给 Agent，团队包本身不需要写代码。

读这篇之前，请先在一个项目里走完 [快速开始](../../quick-start.md)。

## 1. 团队包里放什么

```
nexum-pack.yaml          # 必需：id、版本，以及可选的档位微调、policy、验证命令
rules/*.md               # 必须遵守的规则：每个任务开始时读取（适合放少量规则）
standards/index.yml      # 规范索引：每条规范写一句话描述
standards/<目录>/<名称>.md   # Agent 会根据任务挑选相关的规范
skills/<名称>/SKILL.md   # 团队自己的 Skill，同时提供给 Claude Code 和 Codex
```

| 内容 | 何时生效 | 适合放什么 |
|---|---|---|
| rules | 每个任务都读取 | 少量、必须始终遵守的规则，例如“禁止提交密钥” |
| standards | Agent 按任务挑选后注入，并记录在任务契约里 | 按场景适用的规范，例如 API 错误格式、测试命名 |
| skills | 作为 Skill 安装进项目，Agent 按需调用 | 团队特有的操作步骤，例如“新增接口的检查清单” |
| policy | 创建任务和验证时自动检查 | 哪些路径至少要用 Strict，例如支付、迁移目录 |

0.1.0 原示例 `examples/team-pack-acme` 与空模板 `templates/pack` 已在 0.2.0 替换为 [`starter-pack/`](../../../starter-pack/)。

## 2. 五分钟建一个最小团队包

```bash
cp -R /path/to/nexum-spec/templates/pack my-team-pack
cd my-team-pack
```

编辑 `nexum-pack.yaml`，至少改 `id`，再加一条 policy：

```yaml
schema: nexum.pack/v1
id: my-team
version: 1.0.0
description: My team's rules and standards.

policy:
  - id: billing-strict
    when: { paths: ["src/billing/**"] }
    minimum_profile: strict
    reason: Billing code moves money; approve the design before changing it.
```

加一条规则 `rules/no-secrets.md`：

```markdown
# Never commit secrets
- No API keys, tokens or passwords in code, tests, specs or evidence.
```

加一条规范 `standards/api/error-format.md`，并在 `standards/index.yml` 里登记：

```yaml
api:
  error-format:
    description: JSON error response shape and HTTP status codes for HTTP handlers
    applies_to: ["src/server*"]      # 可选：这些路径下优先推荐
```

`description` 要写清“什么场景用”。Agent 就是靠这一句话判断要不要注入这条规范。

提交，打标签，推送到团队的 git 服务：

```bash
git init -b main && git add -A && git commit -m "my-team pack v1.0.0"
git tag v1.0.0
git remote add origin <团队包仓库地址> && git push -u origin main --tags
```

## 3. 在项目里接入

在已经初始化过 Nexum Spec 的项目里，对 Agent 说：

> 把团队包接入这个仓库：地址 `<团队包仓库地址>`，id 是 `my-team`，版本 `v1.0.0`。

Agent 会：

1. 在 `.nexum/project.yaml` 的 `packs` 里加入这一项；
2. 按你本机的 git 凭据拉取团队包，把标签解析成具体提交，写入 `.nexum/packs.lock.json`；
3. 把团队 Skill 安装到 `.claude/skills/` 和 `.agents/skills/`，名字形如 `nexum-pack--my-team--<名称>`；
4. 在 `AGENTS.md` 里登记必须遵守的规则，并跑一遍检查。

接入后提交 `.nexum/project.yaml`、`.nexum/packs.lock.json` 和 `AGENTS.md`。团队包的检出目录和安装出来的 Skill 已被 `.gitignore` 忽略，其他成员拉取代码后对 Agent 说一句“同步团队包”即可得到完全相同的版本。安装了新的团队 Skill 后，要重新打开 Agent 会话。

> 在 Codex 的 `workspace-write` 沙箱里需要注意两点：
> - 拉取远程团队包需要联网，沙箱默认不能联网；
> - 沙箱禁止写入 `.agents/`，团队 Skill 装不进 Codex 的 Skill 目录（实测）。
>
> 遇到这两种情况时，团队包仍会完成同步和锁定，规则和规范照常可用，Agent 会提示哪些 Skill 没装上。请允许 Codex 提权执行同步，或者在普通终端里对仓库再同步一次，然后重新打开会话。

## 4. 接入后会发生什么

- 改到 `src/billing/**` 的任务会自动升到 Strict。Agent 会转述你写的 `reason`，并在改代码前请你批准方案。
- 写 spec 时，Agent 会从规范索引里挑出相关条目，告诉你选了哪几条，然后按它们实现。
- 团队包里定义的验证命令，会和项目自己的命令一起参与每次验证。

## 5. 升级与覆盖

| 需求 | 做法 |
|---|---|
| 发布新版本 | 在团队包仓库提交并打新标签，例如 `v1.1.0` |
| 项目升级到新版本 | 对 Agent 说“把团队包 my-team 升级到 v1.1.0”。进行中的任务记录了开始时注入的规范摘要，检查时会提示哪些规范已经变化，以便按新版本复核 |
| 项目要用自己的方式运行某个团队命令 | 在 `.nexum/project.yaml` 里定义同 id 的命令。团队包要求必跑的命令，覆盖后仍然必跑 |
| 项目调整 Lite / Strict 的默认强度 | 在 `.nexum/project.yaml` 的 `profiles` 里调整，例如 `lite: { tests: ac_traced }` |
| 项目想放宽团队 policy | 不支持。policy 只能抬高要求，项目可以追加自己的 policy |

## 6. 在 CI 里检查团队包与任务记录

CI 里先同步团队包，再检查。工具位于插件的发布标签中（`bin/` 下带有各平台的预编译程序），请固定插件版本：

```bash
<nexum-spec 发布标签检出目录>/bin/nexum packs sync
<nexum-spec 发布标签检出目录>/bin/nexum check
```

`check` 会确认团队包已经按锁定的提交检出、任务记录完整、需要批准的任务批准有效、已完成的任务有通过的验证记录。退出码为 0 表示通过。团队包是私有仓库时，CI 需要能读取它的凭据。

这项检查只校验记录是否完整一致，不会重新运行验证命令，也不是安全门禁。需要可信审批和受保护的 CI 重新验证时，请使用 Nexum Coding Harness。

参考：[配置说明](configuration.md) · [常见问题](../../troubleshooting.md)
