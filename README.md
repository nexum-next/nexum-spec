# Nexum Spec

**让团队在已有仓库里落地 Spec Coding：小改动不增负担，高风险改动有章法，完成要有证据。**

Nexum Spec 是一个同时支持 Claude Code 与 Codex 的原生插件。你像平时一样用自然语言描述改动，它负责：

- **路由**：判断这次改动是直接做、扩展已有任务，还是新建 Lite / Strict 任务；
- **按风险定强度**：两个档位、六个开关，团队用 policy 规定哪些路径至少要 Strict；
- **团队规约 git 化**：rules、standards、skills、policy 放在团队自己的 git 仓库，项目锁定版本，按任务按需注入；
- **证据由脚本产生**：真实运行验证命令，逐条追溯验收标准，用实际 diff 复核 policy，绑定到具体代码版本；
- **可升级**：任务协议是 Nexum Coding Harness 的子集，团队需要可信审批与 CI 门禁时直接升级，不迁移任何文件。

> English summary: Nexum Spec is a Claude Code + Codex plugin for risk-adaptive spec coding.
> It routes each change (direct / update / new Lite or Strict task), applies team policy floors,
> injects git-versioned team standards on demand, and records delivery evidence produced by real
> command runs. Its task protocol is a subset of Nexum Coding Harness, so teams can upgrade in place.

## 10 分钟上手

完整步骤见 **[快速开始](docs/quick-start.md)**。概要如下：

**1. 安装插件**（只需要 `git`；插件自带 macOS、Linux 与 Windows 的预编译程序，Windows 尚未验证）

先获取 nexum-spec 的发布标签（克隆后检出 `vX.Y.Z`，或解压发布包；`bin/` 下带有预编译程序），下文用 `/path/to/nexum-spec` 表示它的位置。用 main 分支时先运行 `cargo build --release --manifest-path cli/Cargo.toml`。

```bash
# Codex（实测 Codex CLI 0.172.0）
codex plugin marketplace add /path/to/nexum-spec
codex plugin add nexum-spec@nexum-spec

# Claude Code（实测 Claude Code 2.1.332）
claude plugin marketplace add /path/to/nexum-spec
claude plugin install nexum-spec@nexum-spec
```

装好后重新打开 Agent 会话。

**2. 在你的仓库里说**

> 用 Nexum Spec 初始化这个仓库

Agent 会探测验证命令（package.json / go.mod / Cargo / pytest / Maven / Gradle / Makefile），先给你看计划写入的文件，你确认后才写入 `.nexum/project.yaml`，并在 `AGENTS.md`、`CLAUDE.md` 里追加一段受管理的说明。你已有的内容不会被改动。

**3. 描述一个改动**

> 用 spec 做：GET /todos 支持 done=true 过滤

小改动走 Lite：Agent 写半页 spec（目标、范围、编号验收标准、验证方式），然后直接实现、验证、收尾，不需要你审批。
如果改动触及团队 policy 标记的路径（比如支付），会自动升到 Strict：Agent 先澄清需求、写完整的 spec 和计划，**由你批准方案后再改业务代码**，最后做独立 review，并为每条验收标准留下验证记录。

**不装插件，先看效果：**在源码目录运行 `bash examples/try-it.sh`。脚本会在临时目录里走一遍完整链路：创建团队包、接入、跑一个 Lite 任务直到通过验证，再演示计费改动被路由到 Strict、在批准前被拦下。

## Lite 与 Strict

| | Lite | Strict |
|---|---|---|
| 适用 | 局部、出错容易发现、能一键回滚 | 核心链路、资金/数据/权限、跨模块契约、难回滚 |
| 澄清 | 只问阻塞性问题（≤3 个，带默认值） | 深度澄清，给出备选方案和取舍 |
| spec | 半页：目标、范围、AC、验证方式 | 再加：现状（file:line）、设计与决策、风险与回退 |
| 计划 | spec 末尾 1–3 步 | plan.md，每步关联 AC |
| 批准 | 无 | 写代码前人工批准；契约内容变化后批准自动失效 |
| 测试 | 跑相关检查 | TDD；每条 AC 有对应测试 |
| review | 自检 | 独立只读 review，输出 pass / fail / cannot_verify |

判断口诀：**改错了，能不能在 review 或测试里一眼发现、一步回滚？** 能就用 Lite；不能或不确定，就用 Strict。
Lite 任务中途发现风险，会原地升级到 Strict，已有工作保留，但需要补齐 spec 和计划并获得批准后才能继续。

六个开关可以按团队调默认值，也可以按任务覆盖，但都不能低于 policy 规定的底线。详见 [docs/configuration.md](docs/configuration.md)。

## 团队资产包

团队的工程资产放在一个普通的 git 仓库里：

```
nexum-pack.yaml         # id、版本、profile 默认值、policy 底线、额外的验证命令
rules/*.md              # 必须遵守的规则：每个任务开始时读取
standards/index.yml     # 每条 standard 一句话描述，Agent 按任务挑选并注入
standards/**/*.md
skills/<name>/SKILL.md  # 团队自己的 Skill，同时安装给 Claude Code 和 Codex
```

项目在 `.nexum/project.yaml` 里引用资产包并锁定 tag，具体 commit 记在 `packs.lock.json`。升级资产包要显式执行；进行中的任务会记录自己用的是哪个版本。完整示例见 [examples/team-pack-acme](examples/team-pack-acme)，可复制的 Starter 在 [templates/pack](templates/pack)，建设方法见 [工程资产建设指南](docs/asset-guide.md)。

## 产物

```
.nexum/tasks/20261208-filter-done/
├── contract.json   # 路由、profile 与开关、命中的 policy、注入的 standards、资产版本、批准记录、生命周期
├── spec.md         # 任务契约（人写 / Agent 写）
├── plan.md         # 仅当 plan=file
├── review.md       # 仅当 review=independent
└── evidence.json   # nexum verify 生成：命令与退出码、AC 追溯、policy 复核结果、代码版本指纹
```

`contract.json` 和 `evidence.json` 只由插件内部脚本写入。在 CI 里可以运行 `<plugin>/bin/nexum check`，校验配置、资产包锁定、批准是否过期、证据是否完整。

## 可信边界

Nexum Spec 提供的是**流程约束和本地证据**，不是安全门禁：

- 批准由 Agent 在你明确同意后记录，绑定到 spec 契约章节的摘要。它不是签名。批准后调整计划步骤不需要重新批准。
- 证据来自你本机的真实命令运行，绑定到 HEAD 和工作区摘要；之后代码或 spec 有任何变化，`done` 都会被拒绝。
- 需要可信审批、受保护的 CI 和合入门禁时，升级到 Nexum Coding Harness。参见 [docs/harness-mapping.md](docs/harness-mapping.md)。

## 和 Superpowers 一起用

不需要 Superpowers；装了也能共存：Strict 任务可以借用它的头脑风暴、计划、TDD、调试和 review 实践，但产物仍写入任务目录，批准仍是同一道门；Lite 任务不会被拖进它的完整流程。参见 [docs/superpowers.md](docs/superpowers.md)。

## 文档

- [快速开始](docs/quick-start.md)
- [团队资产接入（Team Pack）](docs/team-pack-quick-start.md)
- [工程资产建设指南](docs/asset-guide.md)：Rules、Standards、Skills、Policy 怎么分、怎么写、怎么提炼
- [工程实战案例](CASE-STUDIES.md)：Lite、Strict、Team Pack 三个案例，与原生 Codex 的真实对照
- [设计说明与参考来源](docs/design.md)
- [配置参考](docs/configuration.md)
- [升级到 Nexum Coding Harness](docs/harness-mapping.md)
- [与 Superpowers 共存](docs/superpowers.md)
- [常见问题与排障](docs/troubleshooting.md)
- [Skill evals](evals/README.md)

## 开发

```bash
cargo build --release --manifest-path cli/Cargo.toml   # 构建内部工具（Rust）
npm test                               # 内部工具的确定性行为（需要 Node.js，仅开发时）
node scripts/dev/check-manifests.mjs   # 插件清单与 Skill frontmatter
bash examples/try-it.sh                # 端到端演示
claude --plugin-dir .                  # 本地加载插件调试
```

MIT License.
