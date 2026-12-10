// Minimal YAML subset parser for Nexum Spec config files. Zero dependencies.
//
// Supported: block mappings and sequences (including `- key: value` items),
// flow sequences/mappings ([a, b], {a: 1}), single/double quoted strings,
// numbers, booleans, null/~, comments, and literal (|) / folded (>) block scalars.
// Not supported (rejected or treated as plain text): anchors, aliases, tags,
// multi-document streams, complex keys. Config files should stay in this subset.

export class YamlError extends Error {
  constructor(message, line) {
    super(line ? `${message} (line ${line})` : message);
    this.line = line;
  }
}

function stripComment(text) {
  let quote = null;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quote) {
      if (c === '\\' && quote === '"') { i++; continue; }
      if (c === quote) quote = null;
      continue;
    }
    if (c === '"' || c === "'") { quote = c; continue; }
    if (c === '#' && (i === 0 || /\s/.test(text[i - 1]))) return text.slice(0, i);
  }
  return text;
}

function tokenize(src) {
  const raw = src.replace(/\r\n?/g, '\n').split('\n');
  const lines = [];
  for (let i = 0; i < raw.length; i++) {
    const r = raw[i];
    if (/^\s*---\s*$/.test(r) && lines.length === 0) continue;
    if (/\t/.test(r.match(/^\s*/)[0])) throw new YamlError('tabs are not allowed for indentation', i + 1);
    const text = stripComment(r).replace(/\s+$/, '');
    if (!text.trim()) continue;
    lines.push({ indent: text.match(/^ */)[0].length, text: text.trim(), no: i + 1 });
  }
  return { lines, raw };
}

function findColon(text) {
  // position of the mapping colon (": " or trailing ":") outside quotes/brackets
  let quote = null, depth = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quote) {
      if (c === '\\' && quote === '"') { i++; continue; }
      if (c === quote) quote = null;
      continue;
    }
    if (c === '"' || c === "'") { if (i === 0 || depth > 0 || /[\s:[{,]/.test(text[i - 1])) quote = c; continue; }
    if (c === '[' || c === '{') depth++;
    else if (c === ']' || c === '}') depth--;
    else if (c === ':' && depth === 0 && (i === text.length - 1 || text[i + 1] === ' ')) return i;
  }
  return -1;
}

function unquoteKey(k) {
  k = k.trim();
  if ((k.startsWith('"') && k.endsWith('"')) || (k.startsWith("'") && k.endsWith("'"))) return parseScalar(k, 0);
  return k;
}

export function parseScalar(s, no) {
  s = s.trim();
  if (s === '' || s === '~' || s === 'null' || s === 'Null' || s === 'NULL') return null;
  if (s === 'true' || s === 'True' || s === 'TRUE') return true;
  if (s === 'false' || s === 'False' || s === 'FALSE') return false;
  if (s[0] === '"') {
    if (!s.endsWith('"') || s.length < 2) throw new YamlError(`unterminated string: ${s}`, no);
    return JSON.parse(s.replace(/\\'/g, "'"));
  }
  if (s[0] === "'") {
    if (!s.endsWith("'") || s.length < 2) throw new YamlError(`unterminated string: ${s}`, no);
    return s.slice(1, -1).replace(/''/g, "'");
  }
  if (s[0] === '[' || s[0] === '{') return parseFlow(s, no);
  if (s[0] === '&' || s[0] === '*' || s[0] === '!') throw new YamlError(`anchors, aliases and tags are not supported: ${s}`, no);
  if (/^[-+]?(0|[1-9]\d*)$/.test(s)) return Number(s);
  if (/^[-+]?(\d+\.\d*|\.\d+|\d+)([eE][-+]?\d+)?$/.test(s)) return Number(s);
  return s;
}

function parseFlow(s, no) {
  let i = 0;
  const ws = () => { while (i < s.length && /\s/.test(s[i])) i++; };
  const value = () => {
    ws();
    if (s[i] === '[') {
      i++; const arr = []; ws();
      if (s[i] === ']') { i++; return arr; }
      for (;;) {
        arr.push(value()); ws();
        if (s[i] === ',') { i++; ws(); if (s[i] === ']') { i++; return arr; } continue; }
        if (s[i] === ']') { i++; return arr; }
        throw new YamlError(`bad flow sequence: ${s}`, no);
      }
    }
    if (s[i] === '{') {
      i++; const obj = {}; ws();
      if (s[i] === '}') { i++; return obj; }
      for (;;) {
        ws();
        const start = i;
        let quote = null;
        while (i < s.length) {
          const c = s[i];
          if (quote) { if (c === quote) quote = null; i++; continue; }
          if (c === '"' || c === "'") { quote = c; i++; continue; }
          if (c === ':') break;
          i++;
        }
        if (s[i] !== ':') throw new YamlError(`bad flow mapping: ${s}`, no);
        const key = unquoteKey(s.slice(start, i)); i++;
        obj[key] = value(); ws();
        if (s[i] === ',') { i++; ws(); if (s[i] === '}') { i++; return obj; } continue; }
        if (s[i] === '}') { i++; return obj; }
        throw new YamlError(`bad flow mapping: ${s}`, no);
      }
    }
    // scalar until , ] }
    const start = i; let quote = null;
    while (i < s.length) {
      const c = s[i];
      if (quote) { if (c === '\\' && quote === '"') { i += 2; continue; } if (c === quote) quote = null; i++; continue; }
      if (c === '"' || c === "'") { quote = c; i++; continue; }
      if (c === ',' || c === ']' || c === '}') break;
      i++;
    }
    return parseScalar(s.slice(start, i), no);
  };
  const v = value(); ws();
  if (i !== s.length) throw new YamlError(`trailing characters in flow value: ${s}`, no);
  return v;
}

export function parseYaml(src) {
  const { lines, raw } = tokenize(String(src));
  let pos = 0;

  function blockScalar(indicator, parentIndent, lineNo) {
    // Collect raw lines after lineNo whose indent > parentIndent (blank lines kept).
    const out = [];
    let i = lineNo; // raw index of next line (lineNo is 1-based of header)
    let blockIndent = null;
    while (i < raw.length) {
      const r = raw[i];
      if (!r.trim()) { out.push(''); i++; continue; }
      const ind = r.match(/^ */)[0].length;
      if (ind <= parentIndent) break;
      if (blockIndent === null) blockIndent = ind;
      out.push(r.slice(Math.min(ind, blockIndent)));
      i++;
    }
    while (out.length && out[out.length - 1] === '') out.pop();
    // advance token pos past consumed lines
    while (pos < lines.length && lines[pos].no <= i) pos++;
    const keep = indicator.includes('+');
    let text = indicator.startsWith('>')
      ? out.join('\n').replace(/([^\n])\n(?=[^\n ])/g, '$1 ')
      : out.join('\n');
    return keep || text === '' ? text : text + '\n';
  }

  function parseValueAfter(rest, line, parentIndent) {
    if (rest === '' ) {
      const next = lines[pos];
      if (next && (next.indent > parentIndent || (next.indent === parentIndent && next.text.startsWith('- ')) || (next.indent === parentIndent && next.text === '-'))) {
        return parseBlock(next.indent);
      }
      return null;
    }
    if (/^[|>][+-]?$/.test(rest)) return blockScalar(rest, parentIndent, line.no);
    return parseScalar(rest, line.no);
  }

  function parseMapping(indent, first) {
    const obj = {};
    let line = first;
    for (;;) {
      const ci = findColon(line.text);
      if (ci < 0) throw new YamlError(`expected "key: value", got: ${line.text}`, line.no);
      const key = unquoteKey(line.text.slice(0, ci));
      if (Object.prototype.hasOwnProperty.call(obj, key)) throw new YamlError(`duplicate key: ${key}`, line.no);
      const rest = line.text.slice(ci + 1).trim();
      pos++;
      obj[key] = parseValueAfter(rest, line, indent);
      const next = lines[pos];
      if (!next || next.indent < indent) return obj;
      if (next.indent > indent) throw new YamlError(`unexpected indentation`, next.no);
      if (next.text.startsWith('- ') || next.text === '-') return obj;
      line = next;
    }
  }

  function parseSequence(indent) {
    const arr = [];
    for (;;) {
      const line = lines[pos];
      if (!line || line.indent !== indent || !(line.text.startsWith('- ') || line.text === '-')) return arr;
      const content = line.text === '-' ? '' : line.text.slice(2).trim();
      if (content === '') {
        pos++;
        const next = lines[pos];
        arr.push(next && next.indent > indent ? parseBlock(next.indent) : null);
        continue;
      }
      const itemIndent = indent + 2 + (line.text.slice(2).length - line.text.slice(2).trimStart().length);
      if (findColon(content) >= 0 && !/^["'[{]/.test(content)) {
        // mapping item: rewrite current token as a virtual mapping line at itemIndent
        lines[pos] = { indent: itemIndent, text: content, no: line.no };
        arr.push(parseMapping(itemIndent, lines[pos]));
      } else if (content.startsWith('- ')) {
        lines[pos] = { indent: itemIndent, text: content, no: line.no };
        arr.push(parseSequence(itemIndent));
      } else {
        pos++;
        arr.push(/^[|>][+-]?$/.test(content) ? blockScalar(content, indent, line.no) : parseScalar(content, line.no));
      }
    }
  }

  function parseBlock(indent) {
    const line = lines[pos];
    if (!line) return null;
    if (line.text.startsWith('- ') || line.text === '-') return parseSequence(line.indent);
    if (findColon(line.text) < 0) {
      pos++;
      return parseScalar(line.text, line.no);
    }
    return parseMapping(line.indent, line);
  }

  if (!lines.length) return null;
  const root = parseBlock(lines[0].indent);
  if (pos < lines.length) throw new YamlError(`unexpected content: ${lines[pos].text}`, lines[pos].no);
  return root;
}
