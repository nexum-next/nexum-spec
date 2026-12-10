<!-- nexum-spec:begin -->
## Nexum Spec

本仓库用 Nexum Spec 管理 AI Coding 任务（插件：nexum-spec）。

- 做任何非平凡改动前，先使用 `nexum-spec` Skill 路由：判断直接做、更新已有任务，还是新建 Lite / Strict 任务。
- 任务契约在 `.nexum/tasks/<id>/contract.json`。**契约里的 profile 与开关优先于任何工作流 Skill 的默认流程（包括 Superpowers）。**
  - Lite 任务：不进入 brainstorming、writing-plans、git worktree 或 subagent 开发流程；只问阻塞性问题。
  - Strict 任务：批准记录有效之前不修改业务代码。
- spec / plan / review 只写在任务目录里，不写到 `docs/superpowers/` 或其他位置。
- 只有 `nexum-verify` 生成的 evidence 能证明完成；不要用自述代替命令结果。
{{rules}}
<!-- nexum-spec:end -->
