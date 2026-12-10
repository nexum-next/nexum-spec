// Regenerates the golden vectors in tests/vectors/*.json through the CLI.
//
//   node tests/vectors/generate.mjs            # writes the files (reference implementation)
//   node tests/vectors/generate.mjs --check    # recomputes and diffs, writes nothing
//
// The committed vectors were generated from the original JavaScript implementation
// (scripts/nexum.mjs, nexum-spec 0.1.0). They are a compatibility contract: changing an
// expected value is a breaking change for Nexum Coding Harness and for existing repositories.
import fs from 'node:fs';
import path from 'node:path';
import { FULL_SPEC, LITE_SPEC } from '../helpers.mjs';
import { VECTORS_DIR, specDigester, planDigester, yamlParser, globMatcher, resolver, treeDigester } from './cli.mjs';

const check = process.argv.includes('--check');

// ---- inputs -------------------------------------------------------------------------------

const SPEC_CASES = [
  ['lite template spec', LITE_SPEC],
  ['full spec', FULL_SPEC],
  ['headings without English key', '# T\n## Goal\ng\n## Scope\ns\n## Acceptance Criteria\n- AC-01: a\n'],
  ['english key is case-insensitive and trimmed', '## 目标 (GOAL)  \ng\n## 范围 ( Scope )\ns\n'],
  ['non-contract sections are ignored', `${FULL_SPEC}\n## 开放问题 (Open Questions)\n- none\n## 计划 (Plan)\n1. x\n`],
  ['section order does not matter', '## 范围 (Scope)\ns\n## 目标 (Goal)\ng\n'],
  ['missing contract sections digest as empty', '## 目标 (Goal)\nonly a goal\n'],
  ['no sections at all', 'just text\nno headings\n'],
  ['text before the first heading is ignored', 'preamble\n\n## 目标 (Goal)\ng\n'],
  ['html comments are removed', '## 目标 (Goal)\nkeep <!-- drop --> this\n<!--\nmulti\nline\n-->\nafter\n'],
  ['unterminated comment is kept', '## 目标 (Goal)\nkeep <!-- open\nstill here\n'],
  ['trailing whitespace and blank lines are ignored', '## 目标 (Goal)   \n\n  g  \t\n\n\n## 范围 (Scope)\n\ts\n'],
  ['leading whitespace is significant', '## 目标 (Goal)\n  indented\n'],
  ['CRLF line endings', '## 目标 (Goal)\r\ng\r\n## 范围 (Scope)\r\ns\r\n'],
  ['lone CR line endings', '## 目标 (Goal)\rg\r## 范围 (Scope)\rs\r'],
  ['byte order mark', '\ufeff## 目标 (Goal)\ng\n'],
  ['## inside a code fence is not a heading', '## 设计与决策 (Design & Decisions)\n```md\n## 目标 (Goal)\nnot a goal\n```\nafter fence\n'],
  ['### subsections belong to their section', '## 验收标准 (Acceptance Criteria)\n### group\n- AC-01: x\n'],
  ['duplicate section: the last one wins', '## 目标 (Goal)\nfirst\n## 目标 (Goal)\nsecond\n'],
  ['heading needs a space after ##', '##目标 (Goal)\ng\n'],
  ['heading with only spaces', '##   \nx\n## 目标 (Goal)\ng\n'],
  ['nested parentheses in heading', '## 目标 (a (Goal)\ng\n## Goal (x)\nh\n'],
  ['empty parentheses fall back to the heading', '## Goal ()\ng\n'],
  ['unicode and emoji content', '## 目标 (Goal)\n支持 emoji 🚀 和 «quotes»\n## 范围 (Scope)\nnaïve café\n'],
  ['line separator characters', '## 目标 (Goal)\na\u2028b\u2029c\n'],
  ['tabs inside lines', '## 目标 (Goal)\na\tb\n'],
  ['non-breaking spaces count as whitespace', '## 目标 (Goal)\u00a0\nx\u00a0\u3000\n'],
  ['plain h1 and h3 headings', '# 目标 (Goal)\nnot a section\n### 范围 (Scope)\nnot a section\n'],
  ['acceptance criteria text change', FULL_SPEC.replace('ignore it', 'ignore it and log it')],
  ['no trailing newline', '## 目标 (Goal)\ng'],
];

const PLAN_CASES = [
  ['unchecked steps', '# Plan\n## Steps\n- [ ] S1 (AC-01): add key\n'],
  ['checked steps digest like unchecked', '# Plan\n## Steps\n- [x] S1 (AC-01): add key\n'],
  ['uppercase X', '# Plan\n## Steps\n- [X] S1 (AC-01): add key\n'],
  ['star bullets and indentation', '# Plan\n  * [x] a\n\t- [x] b\n-[x] c\n'],
  ['plus bullets are not checkboxes', '# Plan\n+ [x] a\n'],
  ['checkbox not at line start is kept', '# Plan\ntext - [x] a\n'],
  ['other bracket contents are kept', '# Plan\n- [-] a\n- [xx] b\n- [ x] c\n'],
  ['dash on the line before the box', '# Plan\n-\n[x] a\n'],
  ['comments and blank lines are ignored', '# Plan\n\n<!-- note -->\n- [x] a   \n\n\n'],
  ['CRLF plan', '# Plan\r\n- [x] a\r\n- [ ] b\r\n'],
  ['line separator before a checkbox', '# Plan\ntext\u2028- [x] a\n'],
  ['unicode steps', '# 计划\n- [x] S1 (AC-01)：实现 🚀\n'],
  ['no trailing newline', '# Plan\n- [x] a'],
];

const YAML_CASES = [
  ['nested maps, sequences of maps, flow values and comments', `
schema: nexum.project/v1   # trailing comment
name: "my app"
packs:
  - id: acme
    source: git@github.com:acme/pack.git
    ref: v1.0.0
policy:
- id: pay
  when: { paths: ["src/pay/**", src/x/*] }
  minimum_profile: strict
empty:
count: 3
ratio: 0.5
flag: false
quoted: 'it''s # not a comment'
`],
  ['block scalars and nested sequences', 'note: |\n  a\n    b\n\n  c\nlist:\n  - - x\n    - y\n  -\n    k: v\n'],
  ['folded scalar', 'f: >\n  one\n  two\n\n  three\n    indented\n  four\n'],
  ['block scalar chomping indicators', 'keep: |+\n  a\n\nstrip: |-\n  b\nplain: |\n  c\n'],
  ['scalars: null, booleans, numbers', 'a: ~\nb: null\nc: True\nd: FALSE\ne: -7\nf: +5\ng: 010\nh: .5\ni: 1e3\nj: 1.0\nk: 0x1F\nl: 1_000\n'],
  ['strings that look special', 'a: "true"\nb: \'3\'\nc: yes\nd: "a\\tb\\u00e9"\ne: "it\\\'s"\nf: a#b\ng: a #b\n'],
  ['colons and quotes in values', 'url: http://example.com:8080/x\nkey with spaces: v\n"quoted: key": 1\ntime: 12:30\n'],
  ['flow collections', 'a: []\nb: {}\nc: [1, [2, 3], {x: y}]\nd: {k: [a, b], "q": \'v\'}\ne: [a, b, ]\n'],
  ['top-level sequence', '- a\n- b: 1\n  c: 2\n-\n- - nested\n'],
  ['comments and blank lines', '# header\n\na: 1 # one\n\n# between\nb: "# not comment"\n'],
  ['duplicate key', 'a: 1\na: 2\n'],
  ['tab indentation', 'a:\n\t- x\n'],
  ['anchors are not supported', 'a: &x 1\n'],
  ['aliases are not supported', 'a: *x\n'],
  ['tags are not supported', 'a: !!str 1\n'],
  ['bad indentation', 'a: 1\n  b: 2\n'],
  ['unterminated string', 'a: "abc\n'],
  ['missing colon in mapping', 'a: 1\nb\n'],
  ['bad flow sequence', 'a: [1, 2\n'],
  ['unicode', 'name: 支付服务\nemoji: "🚀"\n'],
  ['CRLF document', 'a: 1\r\nb:\r\n  - x\r\n'],
];

const GLOB_CASES = [
  ['src/payments/**', ['src/payments/a/b.js', 'src/payments/x.js', 'src/payments', 'src/paymentsx/a.js', 'src/payments/']],
  ['**/migrations/**', ['db/migrations/001.sql', 'migrations/001.sql', 'a/b/migrations/c/d.sql', 'xmigrations/1.sql']],
  ['src/*.js', ['src/a.js', 'src/a/b.js', 'src/.js', 'src/a.jsx']],
  ['**', ['a', 'a/b/c', '.hidden/x']],
  ['**/*.md', ['README.md', 'docs/a.md', 'docs/x/y.md', 'docs/a.mdx']],
  ['docs/**/*.md', ['docs/a.md', 'docs/x/y.md', 'docsx/a.md']],
  ['a**b', ['ab', 'a/x/b', 'axb']],
  ['file?.txt', ['file1.txt', 'file12.txt', 'file/.txt']],
  ['src/(a)+[b]{c}.$^|.js', ['src/(a)+[b]{c}.$^|.js', 'src/a.js']],
  ['src/payments', ['src/payments', 'src/payments/a.js']],
  ['*', ['a', 'a/b', '']],
  ['src/**/', ['src/a/', 'src/a']],
  ['dir.x/*', ['dir.x/a', 'dirxx/a']],
  ['支付/**', ['支付/a.js', '支付']],
];

const POLICY_CASES = [
  ['no policies: default profile', {}, { paths: ['src/app.js'] }],
  ['policy raises lite to strict', { policies: [{ id: 'payments', when: { paths: ['src/payments/**'] }, minimum_profile: 'strict', reason: 'money' }] }, { paths: ['src/payments/pay.js'] }],
  ['policy does not match other paths', { policies: [{ id: 'payments', when: { paths: ['src/payments/**'] }, minimum_profile: 'strict' }] }, { paths: ['src/app.js'] }],
  ['only matching paths are listed', { policies: [{ id: 'payments', when: { paths: ['src/payments/**'] }, minimum_profile: 'strict' }] }, { paths: ['src/app.js', 'src/payments/a.js', 'src/payments/b.js'] }],
  ['policy without when always applies', { policies: [{ id: 'all', require: { tests: 'ac_traced' } }] }, { paths: [] }],
  ['require raises single knobs and reports clamping', { policies: [{ id: 'db', when: { paths: ['**/migrations/**'] }, require: { review: 'independent', tests: 'ac_traced' } }] }, { paths: ['db/migrations/1.sql'] }],
  ['task override below a floor is clamped', { policies: [{ id: 'db', when: { paths: ['db/**'] }, require: { approval: 'before_code' } }] }, { paths: ['db/x'], overrides: { approval: 'none' } }],
  ['task override above a floor is kept', { policies: [{ id: 'db', when: { paths: ['db/**'] }, require: { tests: 'ac_traced' } }] }, { paths: ['db/x'], overrides: { tests: 'tdd' } }],
  ['requested strict stays strict', {}, { paths: ['src/app.js'], profile: 'strict' }],
  ['project default profile', { default_profile: 'strict' }, { paths: ['src/app.js'] }],
  ['project tunes a profile', { profiles: { lite: { tests: 'ac_traced' } } }, { paths: ['src/app.js'] }],
  ['project tuning cannot undercut a minimum profile floor', { profiles: { strict: { approval: 'none' } }, policies: [{ id: 'pay', when: { paths: ['pay/**'] }, minimum_profile: 'strict' }] }, { paths: ['pay/a'] }],
  ['several policies combine to the maximum', { policies: [
    { id: 'a', when: { paths: ['a/**'] }, require: { tests: 'tdd' } },
    { id: 'b', when: { paths: ['b/**'] }, require: { review: 'independent', tests: 'ac_traced' } },
    { id: 'c', when: { paths: ['c/**'] }, minimum_profile: 'lite' },
  ] }, { paths: ['a/1', 'b/1', 'c/1'] }],
  ['multiple globs in one policy', { policies: [{ id: 'core', when: { paths: ['src/core/**', 'lib/*.js'] }, minimum_profile: 'strict' }] }, { paths: ['lib/x.js', 'lib/y/z.js'] }],
  ['unknown profile is a usage error', {}, { paths: [], profile: 'medium' }],
  ['invalid override value is a usage error', {}, { paths: [], overrides: { tests: 'sometimes' } }],
  ['unknown knob in a policy is a usage error', { policies: [{ id: 'x', require: { speed: 'fast' } }] }, { paths: [] }],
  ['policy referencing an unknown profile is a usage error', { policies: [{ id: 'x', minimum_profile: 'gold' }] }, { paths: [] }],
];

const PACK_YAML = 'schema: nexum.pack/v1\nid: t\nversion: 1.0.0\n';
const TREE_CASES = [
  ['manifest only', { 'nexum-pack.yaml': PACK_YAML }],
  ['ICU collation order of ASCII names', Object.fromEntries([
    'nexum-pack.yaml', 'README.md', 'rules/a.md', '_x', '-x', '.x', '~x', '1', '10', '2', 'a b', 'a_b', 'a-b', 'a.b', 'ab',
    'b', 'Z', 'x-y.md', 'x.md', 'x_y.md', 'xy.md', 'a,', 'a;', 'a!', "a'", 'a(', 'a[', 'a{', 'a@', 'a&', 'a#', 'a%',
    'a^', 'a+', 'a=', 'a$', 'a1', 'Ab.md', 'zz', 'dir/a', 'dir-x/b', 'dir.x/c', 'dir_x/d', 'dirx/e',
  ].map((f) => [f, f === 'nexum-pack.yaml' ? PACK_YAML : `content of ${f}\n`]))],
  ['nested directories and unicode content', {
    'nexum-pack.yaml': PACK_YAML,
    'standards/index.yml': 'api:\n  errors:\n    description: 错误格式\n',
    'standards/api/errors.md': '# 错误 🚨\n',
    'rules/no-secrets.md': '# no secrets\r\n',
    'empty.txt': '',
  }],
];

// ---- generation ----------------------------------------------------------------------------

function build() {
  const spec = specDigester();
  const plan = planDigester();
  const yaml = yamlParser();
  const glob = globMatcher();
  const resolve = resolver();
  const tree = treeDigester();
  return {
    'digests.json': {
      description: 'spec_digest (contract sections of spec.md) and plan_digest (plan.md) as recorded in approval records and evidence. Inputs are the exact file contents.',
      spec: SPEC_CASES.map(([name, md]) => ({ name, md, spec_digest: spec(md) })),
      plan: PLAN_CASES.map(([name, md]) => ({ name, md, plan_digest: plan(md).plan_digest })),
    },
    'yaml.json': {
      description: 'YAML subset accepted in config files. value = parsed document; error/line = rejection message and 1-based line.',
      cases: YAML_CASES.map(([name, yamlText]) => ({ name, yaml: yamlText, ...yaml(yamlText) })),
    },
    'glob.json': {
      description: 'Glob semantics of policy when.paths and standards applies_to (matched against repository-relative paths).',
      cases: GLOB_CASES.flatMap(([g, files]) => files.filter((f) => f !== '').map((f) => ({ glob: g, path: f, match: glob(g, f) }))),
    },
    'policy.json': {
      description: 'Profile and policy resolution (resolve --json without the profiles listing). config = project.yaml policy/profiles/default_profile; request = planned paths, requested profile, task overrides. Error cases record the exit code and stderr.',
      cases: POLICY_CASES.map(([name, config, request]) => ({ name, config, request, expected: resolve(config, request) })),
    },
    'tree.json': {
      description: 'Digest of a local (non-git) team pack checkout, recorded as "local:<digest>" in packs.lock.json. files = path -> UTF-8 content.',
      cases: TREE_CASES.map(([name, files]) => ({ name, files, digest: tree(files) })),
    },
  };
}

const outputs = build();

// While the JS implementation was present (before the Rust rewrite), this cross-checked the CLI-observed digests against its
// functions directly, so the vectors cannot drift from what the approval code computes.
const specLib = path.join(VECTORS_DIR, '..', '..', 'scripts', 'lib', 'spec.mjs');
if (fs.existsSync(specLib)) {
  const { contractDigest, planDigest } = await import(specLib);
  const d = outputs['digests.json'];
  for (const c of d.spec) if (contractDigest(c.md) !== c.spec_digest) throw new Error(`spec digest mismatch: ${c.name}`);
  for (const c of d.plan) if (planDigest(c.md) !== c.plan_digest) throw new Error(`plan digest mismatch: ${c.name}`);
  console.log('cross-checked digests against scripts/lib/spec.mjs');
}
let differs = 0;
for (const [file, value] of Object.entries(outputs)) {
  const p = path.join(VECTORS_DIR, file);
  const text = JSON.stringify(value, null, 2) + '\n';
  if (check) {
    const same = fs.existsSync(p) && fs.readFileSync(p, 'utf8') === text;
    if (!same) differs++;
    console.log(`${same ? 'same   ' : 'DIFFERS'} ${file}`);
  } else {
    fs.writeFileSync(p, text);
    console.log(`wrote ${file}`);
  }
}
if (differs) process.exit(1);
