# API error format

Every error response is JSON: `{ "error": { "code": "<UPPER_SNAKE>", "message": "<human text>" } }`.

- 400 `INVALID_INPUT` for validation failures; include the field name in `message`.
- 404 `NOT_FOUND` when the resource does not exist.
- 409 `CONFLICT` for duplicate or stale writes.
- Never leak stack traces or internal ids in `message`.

Why: clients branch on `code`, not on message text or status alone.
