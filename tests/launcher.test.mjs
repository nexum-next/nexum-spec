import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import crypto from 'node:crypto';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';

const execFileAsync = promisify(execFile);
const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

function resolveTargetAsset() {
  const osMap = {
    darwin: 'apple-darwin',
    linux: 'unknown-linux-musl',
    win32: 'pc-windows-msvc',
  };
  const archMap = {
    arm64: 'aarch64',
    x64: 'x86_64',
  };
  const osPart = osMap[process.platform];
  const archPart = archMap[process.arch];
  const ext = process.platform === 'win32' ? '.exe' : '';
  return osPart && archPart ? `nexum-${archPart}-${osPart}${ext}` : null;
}

function findRealBinary(asset) {
  const candidates = [
    path.join(repoRoot, 'bin', asset),
    path.join(repoRoot, 'cli/target/release/nexum'),
    path.join(repoRoot, 'cli/target/debug/nexum'),
    // Sibling main checkout when running inside an isolated worktree
    path.resolve(repoRoot, '../nexum-spec/cli/target/release/nexum'),
    path.resolve(repoRoot, '../nexum-spec/cli/target/debug/nexum'),
  ];
  return candidates.find((p) => fs.existsSync(p));
}

test('bin/nexum lazily downloads, SHA-256 verifies, caches, and respects opt-out', async (t) => {
  if (process.platform === 'win32') {
    t.skip('POSIX sh launcher test runs on macOS/Linux');
    return;
  }
  const asset = resolveTargetAsset();
  assert.ok(asset, `unsupported test platform ${process.platform}/${process.arch}`);

  const realBin = findRealBinary(asset);
  if (!realBin) {
    t.skip('no compiled nexum binary available in repo');
    return;
  }

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'nexum-launcher-test-'));
  t.after(() => fs.rmSync(tmpDir, { recursive: true, force: true }));

  const cacheDir = path.join(tmpDir, 'cache');
  const fakePkg = path.join(tmpDir, 'pkg');
  fs.mkdirSync(path.join(fakePkg, 'bin'), { recursive: true });
  const launcher = path.join(fakePkg, 'bin/nexum');
  fs.copyFileSync(path.join(repoRoot, 'bin/nexum'), launcher);
  fs.chmodSync(launcher, 0o755);
  fs.copyFileSync(path.join(repoRoot, 'package.json'), path.join(fakePkg, 'package.json'));
  fs.symlinkSync(path.join(repoRoot, 'starter-pack'), path.join(fakePkg, 'starter-pack'));
  const symlinkedBin = path.join(tmpDir, 'nexum-link');
  fs.symlinkSync(launcher, symlinkedBin);

  const binBuf = fs.readFileSync(realBin);
  const sha = crypto.createHash('sha256').update(binBuf).digest('hex');

  let hits = 0;
  let badChecksum = false;
  const server = http.createServer((req, res) => {
    hits += 1;
    if (req.url && req.url.endsWith('/SHA256SUMS')) {
      const digest = badChecksum ? '0'.repeat(64) : sha;
      res.end(`${digest}  ${asset}\n`);
      return;
    }
    if (req.url && req.url.endsWith(`/${asset}`)) {
      res.end(binBuf);
      return;
    }
    res.statusCode = 404;
    res.end('not found');
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());

  const { port } = server.address();
  const base = `http://127.0.0.1:${port}/release`;

  // 1. Opt-out via NEXUM_NO_AUTO_DOWNLOAD=1 makes zero HTTP calls
  hits = 0;
  await assert.rejects(
    execFileAsync(launcher, ['version', '--json', '{"version":1}'], {
      env: { ...process.env, NEXUM_CACHE_DIR: cacheDir, NEXUM_RELEASE_BASE: base, NEXUM_NO_AUTO_DOWNLOAD: '1' },
    }),
    (err) => err.code === 2,
  );
  assert.equal(hits, 0, 'opt-out must not contact network');

  // 2. Bad SHA-256 fails closed and does not poison cache
  badChecksum = true;
  hits = 0;
  await assert.rejects(
    execFileAsync(launcher, ['version', '--json', '{"version":1}'], {
      env: { ...process.env, NEXUM_CACHE_DIR: cacheDir, NEXUM_RELEASE_BASE: base },
    }),
    (err) => err.code === 2 && String(err.stderr).includes('SHA-256 verification failed'),
  );
  assert.equal(hits, 2);

  // 3. Valid download verifies, caches, and executes
  badChecksum = false;
  hits = 0;
  const first = await execFileAsync(launcher, ['version', '--json', '{"version":1}'], {
    env: { ...process.env, NEXUM_CACHE_DIR: cacheDir, NEXUM_RELEASE_BASE: base },
  });
  const parsed = JSON.parse(first.stdout);
  assert.equal(parsed.ok, true);
  assert.equal(parsed.version, 1);
  assert.equal(hits, 2);

  // 4. Subsequent run via symlink hits local cache with 0 HTTP calls
  hits = 0;
  const second = await execFileAsync(symlinkedBin, ['version', '--json', '{"version":1}'], {
    env: { ...process.env, NEXUM_CACHE_DIR: cacheDir, NEXUM_RELEASE_BASE: base },
  });
  assert.equal(JSON.parse(second.stdout).ok, true);
  assert.equal(hits, 0);
});
