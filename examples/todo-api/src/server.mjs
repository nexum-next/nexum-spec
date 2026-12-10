import http from 'node:http';
import { createTodo, listTodos } from './todos.mjs';

export function handler(req, res, body) {
  if (req.method === 'GET' && req.url === '/todos') return send(res, 200, listTodos());
  if (req.method === 'POST' && req.url === '/todos') return send(res, 201, createTodo(body.title));
  return send(res, 404, { error: { code: 'NOT_FOUND', message: 'route not found' } });
}

function send(res, status, payload) {
  res.statusCode = status;
  res.setHeader('content-type', 'application/json');
  res.end(JSON.stringify(payload));
}

if (process.argv[1] && process.argv[1].endsWith('server.mjs')) {
  http.createServer((req, res) => {
    let raw = '';
    req.on('data', (c) => (raw += c));
    req.on('end', () => handler(req, res, raw ? JSON.parse(raw) : {}));
  }).listen(3000);
}
