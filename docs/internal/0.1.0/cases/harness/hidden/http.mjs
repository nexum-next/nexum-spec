// Minimal in-process HTTP driver for src/server.mjs handler(req, res, body).
export async function call(handler, method, url, body) {
  const res = { statusCode: 200, headers: {}, setHeader(k, v) { this.headers[k] = v; }, end(s) { this.raw = s; } };
  await handler({ method, url, headers: {} }, res, body ?? {});
  let json; try { json = JSON.parse(res.raw); } catch { json = undefined; }
  return { status: res.statusCode, body: json };
}
