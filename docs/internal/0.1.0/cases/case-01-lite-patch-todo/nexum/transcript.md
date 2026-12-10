# Transcript — case-01-lite-patch-todo / nexum

Real `codex exec` run (Codex CLI 0.172.0). User messages verbatim; agent messages are the agent's final message of each turn, verbatim. Full logs: `logs/`.

## Turn 1

**User**

> 新增接口 PATCH /todos/:id，请求体为 {"done": true|false}，用来更新待办的完成状态，返回 200 和更新后的待办；待办不存在时返回 404。

**Agent**

已新增 `PATCH /todos/:id`。传入 `{"done": true}` 或 `{"done": false}`，只更新完成状态。

| 场景 | 响应 |
|---|---|
| 更新成功 | `200`，返回更新后的完整待办 |
| 待办不存在 | `404 NOT_FOUND` |
| 缺少 `done`、值不是布尔类型，或 JSON 无效 | `400 INVALID_INPUT` |

现有 GET 和 POST 行为不变，README 已更新。Nexum 验证通过，6 条验收标准、7 项测试及 lint 和团队检查全部通过，任务已关闭。[验证记录](<repo>/.nexum/tasks/20261208-patch-todo-done/evidence.json)
