import { execSync } from 'node:child_process';
import { writeFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';

const poolEnv = Object.fromEntries(
  execSync('teamclaude env', { encoding: 'utf8' })
    .split('\n')
    .filter((l) => l.startsWith('export '))
    .map((l) => l.replace(/^export /, '').split('='))
    .map(([k, v]) => [k, v.replace(/^["']|["']$/g, '')])
);

// Compact well before the model ceiling so follow-ups don't die mid-loop (upstream #2707).
const baseEnv = { CLAUDE_CODE_AUTO_COMPACT_WINDOW: '120000' };

const claude = (o) => ({ CLAUDE_CODE: { ...o, env: { ...baseEnv, ...(o.env ?? {}) } } });
const pool = (o) => claude({ ...o, env: poolEnv });

const profiles = {
  executors: {
    CLAUDE_CODE: {
      DEFAULT: claude({ dangerously_skip_permissions: true }),
      PLAN: claude({ plan: true, model: 'opus', effort: 'xhigh' }),
      BUILD: claude({ model: 'sonnet', effort: 'high', dangerously_skip_permissions: true }),
      GRUNT: claude({ model: 'haiku', effort: 'medium', dangerously_skip_permissions: true }),
      // What `ct` runs: opus through the account pool. The daily driver, so it is here too.
      POOL: pool({ model: 'opus', effort: 'high', dangerously_skip_permissions: true }),
      POOL_PLAN: pool({ plan: true, model: 'opus', effort: 'xhigh' }),
      POOL_BUILD: pool({ model: 'sonnet', effort: 'high', dangerously_skip_permissions: true }),
      POOL_GRUNT: pool({ model: 'haiku', effort: 'medium', dangerously_skip_permissions: true }),
      // _LOOP keeps one session and leans on auto-compaction; _RALPH starts fresh each tick.
      BUILD_LOOP: claude({ model: 'sonnet', effort: 'high', dangerously_skip_permissions: true }),
      GRUNT_LOOP: claude({ model: 'haiku', effort: 'medium', dangerously_skip_permissions: true }),
      GRUNT_RALPH: claude({ model: 'haiku', effort: 'medium', dangerously_skip_permissions: true }),
      POOL_BUILD_LOOP: pool({ model: 'sonnet', effort: 'high', dangerously_skip_permissions: true }),
      POOL_BUILD_RALPH: pool({ model: 'sonnet', effort: 'high', dangerously_skip_permissions: true }),
      POOL_LOOP: pool({ model: 'opus', effort: 'high', dangerously_skip_permissions: true }),
      POOL_RALPH: pool({ model: 'opus', effort: 'high', dangerously_skip_permissions: true }),
      ROUTER: claude({ claude_code_router: true, dangerously_skip_permissions: true }),
    },
  },
};

const target = process.argv[2] ?? join(process.cwd(), 'dev_assets');
mkdirSync(target, { recursive: true });
const out = join(target, 'profiles.json');
writeFileSync(out, JSON.stringify(profiles, null, 2) + '\n');
console.log('wrote', out, '| pool vars:', Object.keys(poolEnv).join(','));
