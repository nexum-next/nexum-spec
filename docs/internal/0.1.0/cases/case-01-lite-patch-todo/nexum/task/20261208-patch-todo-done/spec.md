# 更新待办完成状态

## 目标 (Goal)

调用方可以通过 `PATCH /todos/:id` 标记待办已完成，或重新标记为未完成。

## 范围 (Scope)

- `src/server.mjs` 新增路由及输入校验，`src/todos.mjs` 更新现有内存中的待办。
- 使用与现有待办相同的数字 ID。只读取请求体中的 `done`，其他字段不参与更新。先验证请求体，再查找待办。
- 保持现有 GET/POST 行为和待办字段不变，不引入持久化存储。在 `test/todos.test.mjs` 补测试，在 `README.md` 记录接口。
- 遵循 `acme:api/error-format` 和 `acme:testing/ac-naming`。

## 验收标准 (Acceptance Criteria)

- AC-01: 对现有待办设置 `done: true` 时返回 200 和完整待办，保留 `id` 和 `title`，列表读取可见更新。
- AC-02: 对已完成的待办设置 `done: false` 时返回 200 和完整待办，列表读取可见更新。
- AC-03: 请求体有效但待办不存在时返回 404 和 JSON 错误 `NOT_FOUND`。
- AC-04: 缺少 `done` 或其值不是布尔类型时返回 400 和 JSON 错误 `INVALID_INPUT`，错误消息注明 `done`，不更改待办。
- AC-05: 请求体不是合法 JSON 时返回 400 和 JSON 错误 `INVALID_INPUT`，不更改待办。
- AC-06: 现有 POST 创建待办仍返回 201 和完整待办，GET 列出待办仍返回 200 和数组。

## 验证方式 (Verification)

- AC-01: cmd:test, test:AC-01 PATCH marks a todo done
- AC-02: cmd:test, test:AC-02 PATCH reopens a completed todo
- AC-03: cmd:test, test:AC-03 PATCH returns NOT_FOUND for a missing todo
- AC-04: cmd:test, test:AC-04 PATCH rejects missing or non-boolean done
- AC-05: cmd:test, test:AC-05 PATCH rejects malformed JSON
- AC-06: cmd:test, test:AC-06 POST and GET retain their existing responses

## 计划 (Plan)

- [x] 新增 PATCH 路由、内存状态更新及验收测试。
- [x] 更新 README，自查实际改动是否符合验收标准。

## 开放问题 (Open Questions)

- 无
