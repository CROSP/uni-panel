# uni-panel

Fork of `BloopAI/vibe-kanban` (Apache-2.0). One local web panel for all projects: plan per task,
execute in a loop overnight, switch models per phase, rotate accounts on quota.

Upstream remote is `upstream`. Keep the fork thin — only the files listed below.

## Status

| Delta | What | State |
|---|---|---|
| D3 | teamclaude account pool wired into executor env | done, verified at runtime |
| D4 | model tier per phase (PLAN/BUILD/GRUNT/ROUTER) | done, verified at runtime |
| D2a | `CLAUDE_CODE_AUTO_COMPACT_WINDOW` on every variant | done, verified at runtime |
| D1 | auto-continue loop (`_LOOP` / `_RALPH`) | done, tests pass, served by API |
| D2b | fresh-context iteration instead of log parsing | done via `_RALPH`, verified end-to-end |
| D5 | iteration number in the process list | done |
| D6 | wall-clock + iteration ceilings, loop-by-default switch | done, tests pass |
| D7 | bulk import of real repos (`scripts/uni-import-repos.mjs`) | done |
| D8 | retry a crashed iteration instead of ending the run | done, verified end-to-end |
| D9 | resume an interrupted loop when the panel restarts | done, verified end-to-end |
| D10 | the completion notification says how the loop ended | done, verified end-to-end |
| D11 | model ladder: a spent agent hands the task to the next one | done, verified end-to-end |
| D12 | plan first, then one commit per ticked box | done, verified end-to-end |
| D13 | environment / project / task tree in the sidebar | done, verified end-to-end |
| D16 | the tree lists every project, not only the busy ones | done, verified end-to-end |
| D14 | an environment or a project may name its own chain of agents | done, verified end-to-end |
| D15 | the plan and its progress visible in the panel | done, verified end-to-end |

Verified 2026-12-05: `cargo test -p executors loop_mode` 3 passed / 0 failed;
`cargo build --bin server` exit 0 on `nightly-2026-08-01`; backend boots on :3001, logs
`Loaded user profile overrides from profiles.json`, and `GET /api/profiles` serves all 12
CLAUDE_CODE variants merged over the 9 built-in executors. `cargo fmt --all`, `pnpm run format`,
`cargo clippy -p executors -p local-deployment --all-targets -- -D warnings`, `ui:check`,
`web-core:check`, `ui:lint`, `local-web:lint` and the i18n key check all clean.

End-to-end, against a throwaway repo holding a three-step `PLAN.md`, run on `GRUNT_LOOP` (haiku)
with `UNI_LOOP_MAX_ITERATIONS=4`:

```
Started FollowUp loop iteration 2/4 … 3/4 … 4/4
Skipping cleanup script — no changes made by coding agent
```

Three commits, one per iteration, in order; all three boxes ticked; the fourth iteration committed
nothing and the task finalized. The ceiling was never reached — **the loop stopped because the work
was done**, which is the whole design.

Same shape on `GRUNT_RALPH` (2026-12-05, `UNI_LOOP_MAX_ITERATIONS=5`): three commits
(`alpha.txt`/`beta.txt`/`gamma.txt`, each ticking its own box), fourth iteration committed nothing,
ceiling untouched. All four processes in the session are `CodingAgentInitialRequest` with no resume
id — fresh context every tick — and each carries the original task prompt followed by the Ralph
instruction, which is `compose_prompt()` doing its job.

Retry, verified against a variant whose command always exits 3, with `UNI_LOOP_MAX_RETRIES=2`:

```
Started FollowUp loop iteration 2/10 … 3/10
Loop for session a55f4c6b-… failed more than 2 times in a row
```

Three failures, two of them retries, then a stop that names its reason. Before this the first
failure ended the task.

Restart recovery, verified by `kill -9`-ing the backend mid-iteration and starting it again:

```
Found orphaned execution process 67ccc91b-… for session ee869db2-…
Marked orphaned execution process 67ccc91b-… as failed
Started FollowUp loop iteration 3/8 for session ee869db2-…
Resumed the loop for session ee869db2-… after a restart
```

The resumed iteration found the plan complete, committed nothing and finalized. Re-run with the
same orphan aged three hours and `UNI_LOOP_RESUME_MINUTES=60`, it is marked failed and left alone —
a night the panel slept through is picked up, last week's is not.

Loop endings, captured by shimming `osascript` so the real notification text is the evidence:

```
Workspace Stopped: notify-a2
⏹ 'notify-a2' stopped after 2 iterations: hit its ceiling of 2 iterations

Workspace Complete: notify-b
✅ 'notify-b' finished its plan after 3 iterations

Workspace Complete: notify-d
✅ 'notify-d' completed successfully
```

The third is a looping variant whose first run committed nothing, which is a plain task and not a
loop ending — hence the unchanged message.

`POOL_GRUNT` verified against the live teamclaude proxy: the task completed exit 0 and the pool's
own counters moved (339 → 344 requests), so the pool is really carrying these runs rather than the
company account quietly taking them.

Disk note: this workspace's `target/` runs ~14G. `reclaim` does not clear cargo targets (it only
clears `.next`, `.turbo`, `coverage`, `.parcel-cache`), so `cargo clean` is the lever here. Never
run `cargo clean` while a build is in flight — two cargo runs over one target dir corrupt it.

## What upstream already gives us (do not rebuild)

- `ExecutorConfig { executor, variant, model_id, agent_id, reasoning_id, permission_policy }`
  — per-attempt model + reasoning override is already a first-class concept.
- `ExecutorAction { typ, next_action: Option<Box<ExecutorAction>> }` with `append_action()`
  — actions are already a linked list. A loop is an appended action, not a new subsystem.
- `CmdOverrides.env` → `ExecutionEnv::with_profile()` → `apply_to_command()`
  — per-variant env injection. This is how teamclaude gets in without code.
- `ClaudeCode { model, effort, agent, plan, dangerously_skip_permissions, claude_code_router, cmd }`
  — flags built at `crates/executors/src/executors/claude.rs:179-187` (`--model`, `--effort`).
- ACP registry client (`crates/executors/src/executors/acp/registry.rs`) pulling
  `cdn.agentclientprotocol.com/registry/v1/latest/registry.json`, plus `acp_server.rs`.
- `relay-*` crates for phone/remote, `mcp` crate (panel is itself an MCP server),
  `worktree-manager`, `review`, `git-host`.

## Profiles (D3 + D4)

Generated by `scripts/gen-uni-profiles.mjs` into `dev_assets/profiles.json` (gitignored —
holds the teamclaude proxy token; regenerate instead of copying).

| Variant | Model | Effort | Account route |
|---|---|---|---|
| `DEFAULT` | inherited | — | company account (`~/.claude`) |
| `PLAN` | opus | xhigh | company account |
| `BUILD` | sonnet | high | company account |
| `GRUNT` | haiku | medium | company account |
| `POOL_BUILD` | sonnet | high | teamclaude pool (rotates on quota) |
| `POOL_GRUNT` | haiku | medium | teamclaude pool |
| `ROUTER` | per claude-code-router config | — | ccr |
| `BUILD_LOOP` | sonnet | high | company account |
| `GRUNT_LOOP` | haiku | medium | company account |
| `GRUNT_RALPH` | haiku | medium | company account |
| `POOL_BUILD_LOOP` | sonnet | high | teamclaude pool |
| `POOL_BUILD_RALPH` | sonnet | high | teamclaude pool |

Import the projects you actually work on (needs the panel running):

```bash
node scripts/uni-import-repos.mjs --dry             # preview
node scripts/uni-import-repos.mjs --days 14         # register everything touched in 14d
```

Regenerate after any teamclaude token change:

```bash
node scripts/gen-uni-profiles.mjs                      # dev build  → dev_assets/
node scripts/gen-uni-profiles.mjs "$HOME/Library/Application Support/ai.bloop.vibe-kanban"
```

Note: VK warns "ANTHROPIC_API_KEY detected, your Anthropic subscription is not being used"
(`claude.rs:917-928`). Cosmetic for the POOL_* variants — the key is the local teamclaude proxy
token and the pool holds OAuth subscription accounts behind it.

## D1 — auto-continue loop (implemented)

Mode is selected by a suffix on the executor variant name — no schema change, no new UI:

| Suffix | Mode | Session per iteration |
|---|---|---|
| `_LOOP` | `LoopMode::FollowUp` | same session, carries context, leans on auto-compaction |
| `_RALPH` | `LoopMode::Ralph` | fresh session, durable state lives in the repo |
| none | `LoopMode::Off` | single shot |

**The stop condition is the commit gate, not a sentinel parser.** Upstream already refuses to
chain when a coding agent produced no commits (`local-deployment/src/container.rs`,
`should_start_next`). The loop prompt tells the agent to commit nothing when the plan is done, so
"finished" and "stalled" collapse into one cheap, honest signal. Only a runaway ceiling is left:
`UNI_LOOP_MAX_ITERATIONS` (default 10), counted from the session's existing coding-agent processes.

Each iteration is one more coding-agent process on the session, so the process list numbers them
(`Coding Agent #3`) once a session has more than one — same definition the ceiling counts, no new
API surface.

Overnight the macOS notification is the only thing that reaches a sleeping human, so it carries the
ending rather than a uniform "completed successfully": a stopped loop is titled `Workspace Stopped`
and names the ceiling it hit. Same rule as the badge — one run is a plain task, not a loop.

Files:
- `crates/executors/src/loop_mode.rs` — mode, ceiling, prompts (`UNI_LOOP_PROMPT`, `UNI_RALPH_PROMPT`)
- `packages/ui/src/components/ProcessListItem.tsx`, `packages/web-core/src/pages/workspaces/ProcessListContainer.tsx`
  — iteration number
- `crates/local-deployment/src/container.rs` — `try_start_loop_iteration()`, called from the
  post-exit path where a task would otherwise finalize. Gated on `should_execute_queued`, so a
  failed or killed iteration never loops.

Anchor points, verified:

- `crates/services/src/services/container.rs:1388` `try_start_next_action()` — reads
  `action.next_action()`, returns early when `None`.
- `crates/local-deployment/src/container.rs:596` — calls it after a process exits, but only when
  `should_start_next` (coding agent must have produced commits).
- `crates/local-deployment/src/container.rs:616` — `has_chained_follow_up`, sitting next to the
  existing `queued_message` path.

When the variant is a loop variant and the task would otherwise finalize, the next iteration is
synthesized instead: a `CodingAgentFollowUpRequest` carrying the latest agent session id for
`_LOOP`, or a `CodingAgentInitialRequest` with the original task prompt restated for `_RALPH`.

Guards are two ceilings, both in `LoopLimits`:

| Env | Default | Bounds |
|---|---|---|
| `UNI_LOOP_MAX_ITERATIONS` | 10 | runaway iteration count |
| `UNI_LOOP_MAX_MINUTES` | 480 | wall clock over the current streak of agent runs |
| `UNI_LOOP_GAP_MINUTES` | 30 | idle gap that ends a streak, so a task resumed tomorrow gets a fresh clock |
| `UNI_LOOP_MAX_RETRIES` | 2 | consecutive failed iterations tolerated; `0` disables retrying |
| `UNI_LOOP_RESUME_MINUTES` | 1440 | how stale an interrupted loop may be and still resume on restart |

A failed iteration is retried rather than ending the run — upstream finalizes on the first
failure, which means one hiccup at 2am costs the whole night. A success anywhere in between
clears the streak. `Killed` is never retried: that is the user stopping it.

Wall clock rather than tokens on purpose: no usable per-process cost is persisted, reaching one
means parsing the normalized log stream, and "do not outlive the night I started you for" is the
bound that actually matters. A stall detector and a completion sentinel are absent on purpose too —
both collapse into the commit gate.

`UNI_LOOP_DEFAULT=ralph|loop` makes every task loop without naming a `_LOOP` variant. Safe by
construction: a run that commits nothing never reaches `try_start_loop_iteration` at all
(`container.rs`, `should_start_next` finalizes first), so a question-answering task cannot loop.

## D11 — the model ladder

One task, many agents. `UNI_LOOP_LADDER` is an ordered list of `EXECUTOR/VARIANT` rungs; when the
agent that just ran is **spent**, the next iteration goes to the next rung.

```
UNI_LOOP_LADDER=CLAUDE_CODE/POOL_BUILD,CLAUDE_CODE/BUILD,CODEX/DEFAULT,CURSOR_AGENT/DEFAULT
```

Spent means one of two things, both already known at the end of an iteration: the process failed,
or it stopped with at least `UNI_LOOP_CONTEXT_PCT` (default 80) of its window used. The second
number comes from the `TokenUsageInfo` entry the agents already emit into the log stream, read off
the live `MsgStore` the same way the turn summary is — no new table, no log parsing subsystem.

**No agent can resume another one's session, so changing rung starts a fresh one**, and a fresh
session is handed the original task again followed by the read-the-repo instruction. That is why
the ladder answers the context problem rather than working around it: a full window is not
compacted, it is replaced by an empty one belonging to a different agent. Wrapping past the last
rung is therefore safe — the first rung comes back empty.

Two details that are easy to get wrong:

- The loop's mode comes from the variant the human first chose, not the rung currently running.
  Otherwise landing on `CODEX/DEFAULT` — a name with no `_LOOP` suffix — would end the loop.
- The instruction depends on whether the session is fresh, not on the mode. An agent inheriting a
  task mid-flight has no memory of it, so it gets the Ralph wording even in `_LOOP` mode.

Verified end-to-end (`UNI_LOOP_CONTEXT_PCT=1` to force a move every iteration):

```
iteration 1  CLAUDE_CODE/GRUNT   feat: create alpha.txt
             moved from CLAUDE_CODE/GRUNT to CLAUDE_CODE/BUILD because the agent was spent
iteration 2  CLAUDE_CODE/BUILD   feat: create beta.txt
             moved from CLAUDE_CODE/BUILD to CLAUDE_CODE/GRUNT because the agent was spent
iteration 3  CLAUDE_CODE/GRUNT   plan complete, no commits
✅ 'ladder4' finished its plan after 3 iterations
```

Cross-agent handover to Codex was verified at the wiring level: the action Codex receives as rung 2
is byte-identical in shape to one from a task opened on Codex directly (same request type, executor,
variant and working dir). Codex then committed nothing — but a control run where **Codex opened** a
half-finished plan committed nothing either, so that is Codex's own behaviour on a partially ticked
plan, not the handover. Codex does real work when it opens an untouched plan.

Installed and therefore usable as rungs here: `claude`, `codex`, `amp`, `cursor-agent`, `opencode`.
`gemini`, `droid`, `qwen` and `copilot` are not installed — naming them would produce a dead rung.

## D12 — plan first

Upstream retired its own task layer: every `/projects/*` route renders "Project functionality has
been retired", there is no local `projects` or `tasks` route module, and `Task`/`Project` have no
`create`. What is left is repo → workspace → agent. So a task has no plan unless one is made.

A task now opens with two chained actions instead of one. `plan_first::opening_action` builds
`PLAN → IMPLEMENT → cleanup` on the executor action list that already existed:

1. the plan variant (opus by default) writes the plan file as a `- [ ]` checklist and commits it,
   and is told to write no code;
2. the variant the human picked implements it, one box per commit, ticking the box in the same
   commit;
3. the loop carries on from there, which is where the ladder and the ceilings already live.

A prompt starting with `quick:` skips planning and runs the task verbatim. Planning is also skipped
when the chosen agent has no plan variant, since planning on `DEFAULT` would silently run a
different model than the tier was chosen for.

The loop's "what was the task" lookup skips plan-phase processes, otherwise a later iteration would
restate *write a plan* to an agent whose job is to implement one.

Verified end-to-end on an empty repo, task "Add slugify() and truncate() to a new file strings.js,
each with tests", started on `BUILD`:

```
GRUNT  plan       docs: add PLAN.md for slugify and truncate      (4 boxes)
BUILD  implement  feat: add slugify() with tests                  [x] 1
BUILD  loop 3/6   feat: slugify throws TypeError on non-string    [x] 2
BUILD  loop 4/6   feat: add truncate() with tests                 [x] 3
BUILD  loop 5/6   feat: validate truncate() arguments             [x] 4
BUILD  loop 6/6   no commits
✅ 'planfirst2' finished its plan after 6 iterations
```

Every box ticked, one commit each, and the run ended because the work was done.

## D13–D15 — the environment / project / task tree

Upstream's project filter reads `allRemoteProjects`, a cloud feature: locally it offers exactly one
option, "No project". Rather than resurrect the retired project entity, the hierarchy comes from
where a repository already lives on disk.

A repository is labelled `environment/project/repo`, or `environment/repo` when it is a project of
its own. `uni-import-repos.mjs` builds that label: a top-level folder listed in its `--env` map is
replaced by the environment it belongs to, and whatever follows is project then repository.

```
products/pdfguru/pdfguru-fe   ->  work/pdfguru/pdfguru-fe
services/backoffice-api       ->  work/backoffice-api
Temp/ufl/ufl-fe               ->  personal/ufl/ufl-fe
Tools/uni-panel               ->  personal/uni-panel
```

One label carries all three levels, so nothing can drift out of step with anything else.
`find_all_with_status` sends it as `repo_label`, the sidebar splits it, and a third layout renders
`environment -> project -> tasks` as nested collapsible sections. The layout button now cycles three
views: by project, by state, then the plain list.

`Workspace::repo_env_project` splits the same label for the backend.

`GET /workspaces/{id}/plan` parses the plan file into steps and a done count, looking at the
workspace root and one level down — where a repository's directory sits — and nowhere deeper, since
that would be somebody's own file rather than the plan this panel wrote. The sidebar shows it as a
`Plan` section, re-read every five seconds because the agent ticks boxes as it commits.

Verified against the live workspaces stream, with workspaces created across two environments:

```
▾ personal
   ▾ DreCRM        Hello             [personal/DreCRM]
   ▾ uni-panel     tree-uni-panel    [personal/uni-panel]
▾ work
   ▾ pdfguru       tree-pdfguru-fe   [work/pdfguru/pdfguru-fe]
   ▾ tbp           tree-tbp-fe       [work/tbp/tbp-fe]
```

The tree is built from the **repository catalogue**, not from the tasks. An environment or a
project with no work in it still shows, because a project you cannot see is a project you cannot
start work in — which is exactly how the first cut of this read as an empty panel. Projects holding
work sort first, the rest stay available underneath, and each carries a `+` that opens the create
form with that project's repositories already chosen.

Environment and project are **not entities**. They are the first two parts of a repository's label,
so there is one source of truth and nothing to keep in step: labelling a repository `clients/acme/api`
is what brings a `clients` environment into being.

## D16 — settings per environment and per project

Scope settings were environment variables named after the scope — `UNI_LOOP_LADDER_WORK_PDFGURU`.
Renaming a repository silently stopped them applying, nothing could list them, and a change meant
restarting the server. They are now rows.

`scope_configs(scope, settings)` holds one row per level: `''` for everything, `work` for an
environment, `work/pdfguru` for a project. `settings` is a `PolicyOverride`, every field optional,
where `None` is not a value but a deferral to the level above. `Policy` is the same shape with every
question settled, and `Policy::resolved` applies the levels general-first so the most specific one
wins field by field — a project can name its own agents while still taking its environment's
ceilings.

`Policy::from_env()` is now the only thing in the loop that reads the process environment: `.env` is
the bottom of the cascade rather than a second mechanism. `LoopLimits`, the ladder, the context
threshold and plan-first all read the resolved policy, so a change takes effect on the next
iteration with no restart.

Scope keys are lowercased on the way in, so two spellings of the same label cannot become two
configurations. `GET /api/scopes` returns every level that exists, with or without settings of its
own, each carrying what it decides and what it resolves to — plus any level that is configured but
no longer has a repository, which is the one thing the environment-variable version could not say.
Moving the last repository out of a level carries its settings along, because that is a rename.

In the panel: the gear on any environment or project row opens its settings — agent chain built from
the installed executors and their variants, loop mode, plan-first, and the four ceilings, each field
showing the inherited value as its placeholder. Every row carries a badge naming the agent that will
run there, in brand colour when the level decided it and grey when it inherited. The gear in the
sidebar header opens the repository list, where typing an environment or project name that does not
exist yet is what creates it, and a button there reaches the defaults for everything.

## D17 — fitted to the account pool

The real constraint on an overnight run here is not the context window, it is quota: eight
teamclaude accounts behind a proxy that rotates at 95%, and `ct` is opus through that pool. Three
things followed from that.

`POOL`, `POOL_PLAN`, `POOL_LOOP` and `POOL_RALPH` were missing from `gen-uni-profiles.mjs` — the
pool variants were sonnet and haiku only, so the daily driver had no profile. The default chain is
now `CLAUDE_CODE/POOL → CLAUDE_CODE/POOL_BUILD → CODEX/DEFAULT`: opus on the pool, sonnet on the
pool, then a different vendor entirely.

`GET /api/pool` parses `teamclaude status`, which is the only interface the proxy has — no JSON
mode, no HTTP endpoint. The sidebar carries one line of it above the search box: how many accounts
are still under the threshold, which one is live, and a popover with each account's session and
weekly figures, spent ones struck through. A night that was going to die at 3am is now visible
before it starts.

`AgentOption.runnable` says whether an agent can actually launch. Most are fetched with `npx` at
run time, so only `DROID` and `CURSOR_AGENT` need a binary; those are checked against `PATH` and
disabled in the chain editor when missing. Putting one on a ladder would otherwise spend an
iteration finding out.

The tree was also wrong in a way the first cut created. A badge on every row saying the same thing
is not information, so a level is labelled only where it changes something the level above decided,
and the twenty-one identical `claude +2` strings became none. Projects with no tasks fold into one
`N without tasks` row per environment, the gear and `+` wait for the pointer, and a long repository
name truncates instead of pushing the badge onto a second line. The settings dialog ends in a
sentence describing what a task there will actually do, built from the draft rather than the stored
row, so it reads true while being edited.

## D2 — auto-compact before context death

Upstream bug this fixes: BloopAI/vibe-kanban#2707 "Out Of Context Errors during Follow Up Messages".

Layer 1, no code: add `CLAUDE_CODE_AUTO_COMPACT_WINDOW` to each variant's `env` in
`gen-uni-profiles.mjs`. Claude Code then compacts at the chosen window instead of the model ceiling.

Layer 2: read context usage off the normalized log stream
(`crates/executors/src/executors/acp/normalize_logs.rs`, already parses agent output). At threshold,
either inject `/compact` as a follow-up, or kill and respawn with a handoff file. Respawn wins —
fresh context plus durable state on disk is the Ralph pattern and avoids summary drift.

## Build

```bash
pnpm install
pnpm run uni        # sources .env, loops by default, then runs pnpm run dev
pnpm run dev        # upstream behaviour: loop only on a _LOOP / _RALPH variant
```

`.env.example` lists the loop knobs; copy it to `.env` (gitignored) to change them.

Rust pinned to `nightly-2026-08-01` (`rust-toolchain.toml`); `cargo-watch` required for
`backend:dev:watch`. Dev assets live in `./dev_assets`, prod in
`~/Library/Application Support/ai.bloop.vibe-kanban`.
