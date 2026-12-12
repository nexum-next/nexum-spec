const todos = new Map();
let nextId = 1;

export function createTodo(title) {
  const todo = { id: nextId++, title, done: false };
  todos.set(todo.id, todo);
  return todo;
}

export function listTodos() {
  return [...todos.values()];
}
