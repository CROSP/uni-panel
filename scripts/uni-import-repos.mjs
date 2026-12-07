import { readdirSync, statSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { homedir } from 'node:os';

const SKIP = new Set([
  'node_modules',
  'target',
  'dist',
  'build',
  'vendor',
  'coverage',
  '.next',
  '.turbo',
  '.venv',
]);

const arg = (name, fallback) => {
  const i = process.argv.indexOf(`--${name}`);
  return i === -1 ? fallback : process.argv[i + 1];
};

// Which top-level folder belongs to which environment. A folder listed here is replaced by
// its environment, so `products/pdfguru/pdfguru-fe` is labelled `work/pdfguru/pdfguru-fe`:
// environment, then project, then repository. Pass --env to change it.
const DEFAULT_ENVS = {
  products: 'work',
  services: 'work',
  shared: 'work',
  Temp: 'personal',
  Tools: 'personal',
  sandbox: 'personal',
};

function readEnvs() {
  const pairs = process.argv
    .map((value, i) => (value === '--env' ? process.argv[i + 1] : null))
    .filter(Boolean);
  if (pairs.length === 0) return DEFAULT_ENVS;
  return Object.fromEntries(
    pairs.flatMap((pair) => {
      const [env, folders] = pair.split('=');
      return (folders ?? '').split(',').map((folder) => [folder.trim(), env.trim()]);
    })
  );
}

const envs = readEnvs();
const root = arg('root', join(homedir(), 'Development'));
const days = Number(arg('days', 14));
const port = arg('port', process.env.BACKEND_PORT ?? '3001');
const dryRun = process.argv.includes('--dry');
const api = `http://127.0.0.1:${port}/api`;

function findRepos(dir, depth = 0) {
  if (depth > 4) return [];
  let entries;
  try {
    entries = readdirSync(dir, { withFileTypes: true });
  } catch {
    return [];
  }
  if (entries.some((e) => e.name === '.git')) return [dir];
  return entries
    .filter((e) => e.isDirectory() && !SKIP.has(e.name) && !e.name.startsWith('.'))
    .flatMap((e) => findRepos(join(dir, e.name), depth + 1));
}

const cutoff = Date.now() - days * 86400_000;
const candidates = findRepos(root)
  .map((path) => ({ path, touched: statSync(join(path, '.git')).mtimeMs }))
  .filter((r) => r.touched >= cutoff)
  .sort((a, b) => b.touched - a.touched);

const res = await fetch(`${api}/repos`).catch(() => null);
if (!res?.ok) {
  console.error(`panel not reachable on ${api} — start it first (pnpm run dev)`);
  process.exit(1);
}
const body = await res.json();
const known = new Set((body.data ?? body).map((r) => r.path ?? r.git_repo_path));

let added = 0;
for (const { path } of candidates) {
  if (known.has(path)) continue;
  const parts = relative(root, path).split(sep);
  const environment = envs[parts[0]];
  const name = environment
    ? [environment, ...(parts.slice(1).length ? parts.slice(1) : [parts[0]])].join('/')
    : parts.join('/');
  if (dryRun) {
    console.log('would add', name, '→', path);
    added += 1;
    continue;
  }
  const r = await fetch(`${api}/repos`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ path, display_name: name }),
  });
  if (r.ok) {
    console.log('added', name);
    added += 1;
  } else {
    console.error('failed', name, r.status, (await r.text()).slice(0, 120));
  }
}

console.log(
  `${added} ${dryRun ? 'would be added' : 'added'} of ${candidates.length} repos touched in the last ${days}d`
);
