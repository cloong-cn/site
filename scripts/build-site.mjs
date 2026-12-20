// Production entry point. scripts/build.mjs stays the standalone Node engine
// and the Rust renderer, so a fallback cannot recursively call this wrapper.
import { spawnSync } from 'node:child_process';
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, realpathSync, renameSync, rmSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(fileURLToPath(new URL('../', import.meta.url)));
const engine = process.env.SITE_BUILD_ENGINE || 'rust';
const args = process.argv.slice(2);
const out = path.resolve(root, process.env.OUT_DIR || 'dist');
const binary = path.join(root, 'engine/target/release', process.platform === 'win32' ? 'site-build.exe' : 'site-build');
const complete = dir => ['index.html', 'sitemap.xml', 'robots.txt', 'rss.xml'].every(name =>
  statSync(path.join(dir, name), { throwIfNoEntry: false })?.isFile());

// A rejected destination must never be retried with the less restrictive Node cleanup.
function checkOutput() {
  const info = lstatSync(out, { throwIfNoEntry: false });
  if (info && (!info.isDirectory() || (readdirSync(out).length && !complete(out)))) {
    throw new Error('请使用空目录或已有的站点构建目录作为 OUT_DIR');
  }
  mkdirSync(path.dirname(out), { recursive: true });
  const dest = path.join(realpathSync(path.dirname(out)), path.basename(out));
  const within = (a, b) => a === b || a.startsWith(b + path.sep);
  const content = path.resolve(root, process.env.CONTENT_DIR || 'content');
  const input = existsSync(content) ? realpathSync(content) : content;
  const prior = process.env.SITE_PREVIOUS && path.resolve(root, process.env.SITE_PREVIOUS);
  const prev = prior && existsSync(prior) ? realpathSync(prior) : null;
  if (dest === path.parse(dest).root || within(realpathSync(root), dest) || within(input, dest) ||
      within(dest, path.join(input, 'blog')) || (prev && (within(prev, dest) || within(dest, prev)))) {
    throw new Error('OUT_DIR 与源码、文章或上一版站点重叠');
  }
}

function run(command, params, dir = out) {
  const result = spawnSync(command, params, {
    cwd: root, stdio: 'inherit', env: { ...process.env, OUT_DIR: dir },
  });
  if (['SIGINT', 'SIGTERM', 'SIGHUP'].includes(result.signal)) throw new Error('构建已取消');
  if (result.status === 0) return true;
  console.error(command, result.error?.message || result.signal || '退出码 ' + result.status);
  return false;
}

function rust() {
  const modified = statSync(binary, { throwIfNoEntry: false })?.mtimeMs;
  const src = path.join(root, 'engine/src');
  let compile = !modified;
  // Container images ship the exact binary built alongside these sources.
  // Never invoke Cargo on a deployment host, even if the binary is missing.
  if (process.env.SITE_PREBUILT === '1') {
    if (!modified) return false;
  } else if (existsSync(src)) {
    try {
      const inputs = ['Cargo.toml', 'Cargo.lock'].map(name => path.join(root, 'engine', name));
      for (const name of readdirSync(src, { recursive: true })) {
        if (name.endsWith('.rs')) inputs.push(path.join(src, name));
      }
      compile ||= inputs.some(file => statSync(file).mtimeMs > modified);
    } catch (error) {
      console.warn(error.message);
      return false;
    }
  }
  if (compile) {
    console.log('编译 Rust 构建引擎');
    if (!run('cargo', ['build', '--release', '--locked', '--manifest-path', 'engine/Cargo.toml', '--target-dir', 'engine/target'])) return false;
  }
  console.log('使用 Rust 构建站点');
  return run(binary, args) && complete(out);
}

function node(dir) {
  console.log('使用 Node.js 构建站点');
  if (!run(process.execPath, ['scripts/build.mjs', ...args], dir) || !complete(dir)) {
    throw new Error('Node.js 构建失败或产物不完整');
  }
}

function build() {
  if (!['node', 'rust'].includes(engine)) throw new Error('SITE_BUILD_ENGINE 应为 node 或 rust');
  checkOutput();
  if (engine === 'node') return node(out);
  if (rust()) return;

  console.warn('Rust 不可用、构建失败或产物不完整，自动回退到 Node.js');
  const retry = mkdtempSync(path.join(path.dirname(out), '.site-retry-'));
  try {
    node(retry);
    rmSync(out, { recursive: true, force: true });
    renameSync(retry, out);
  } finally {
    rmSync(retry, { recursive: true, force: true });
  }
}

try {
  build();
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
