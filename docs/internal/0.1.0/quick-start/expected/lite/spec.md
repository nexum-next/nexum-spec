# GET /todos 支持 done=true 过滤

## 目标 (Goal)

调用方可以通过 `GET /todos?done=true` 只读取已完成的待办事项。

## 范围 (Scope)

- 在 `src/server.mjs` 的 GET 列表路由支持可选查询参数，在 `test/todos.test.mjs` 覆盖请求处理行为，在 `README.md` 记录用法。
- 不新增完成待办的写入接口，不改 POST 路由、存储或响应格式。仅以小写 `true` 开启筛选。

## 验收标准 (Acceptance Criteria)

- AC-01: 列表同时包含已完成和未完成项时，`GET /todos?done=true` 返回 HTTP 200 与按原顺序排列的全部已完成项，不包含未完成项。
- AC-02: 没有已完成项时，`GET /todos?done=true` 返回 HTTP 200 和空 JSON 数组。
- AC-03: `GET /todos` 不传查询参数时，仍返回 HTTP 200 和原顺序的全部待办。
- AC-04: `GET /todos` 的查询中未指定 `done=true` 时（例如 `done=false`、`done=TRUE`、`done=` 或无关参数），返回 HTTP 200 和原顺序的全部待办。

## 验证方式 (Verification)

- AC-01: cmd:test, test:AC-01 GET todos returns only completed items in order
- AC-02: cmd:test, test:AC-02 GET todos returns an empty array when no items are completed
- AC-03: cmd:test, test:AC-03 GET todos without a query still returns all items
- AC-04: cmd:test, test:AC-04 GET todos ignores queries that do not enable the done filter

## 计划 (Plan)

1. [x] 为 GET 列表路由读取查询参数并实现只读筛选。
2. [x] 补齐请求处理测试和用法说明，运行项目 lint 与测试。

## 开放问题 (Open Questions)

- 无。
