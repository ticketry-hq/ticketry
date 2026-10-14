# Feature-area sweep

Run `bun run e2e:verify --feature <area-id>` from the checkout to update its
map entry and corresponding suite in place. Repeat `--feature` for multiple
areas. Omit `--feature` for a full sweep, including new unmapped folders and
orphan suites discovered by the delivered contract checks.

Each sweep covers the compiled edition: Pocock by default, or core with
`TICKETRY_EDITION=core bun run e2e:verify`. Full sweeps list unavailable areas
under **Skipped by edition**; explicitly selecting one fails before any agent
starts. Stack builds, exploration, setup and suite verification use the same
edition. Manual entries receive source/map comparison without claimed live
proof. Desktop-only browser exclusions retain assigned desktop exploration
and report unavailable paths; they receive no impossible browser-suite command. Run both
editions separately for evidence across the complete product.

Flags: `--concurrency` (default 3), `--model`, `--effort`, and
`--agent-timeout` in minutes (default 45). There is no dry-run or report-only
mode. Paid calls start only after prerequisite checks and write-set validation.
The delivered map/registry and I2/I4/I5 interfaces must exist in this checkout;
the command never copies them from another checkout or invents a registry.

Each live area gets an isolated web stack and a fresh external Playwright
browser endpoint that sandboxed Codex connects to. Desktop areas additionally
hold the serialized disposable desktop slot. Manual areas compare code and
map without a stack. Private suite ports are independent from exploration.
`run-area-suite.mjs` consumes the delivered runner's selection, command and
result contracts while honoring those private ports.

After all agents stop, a full sweep runs one shared-file reconciler with up
to two repair passes for remaining map/counterpart violations. The orchestrator
verifies changed runnable areas, all suites through I5, and Studio tests.
Shared requests permit the map index, feature-map test/runner directories,
E2E `support.ts`, `support/`, `helpers/`, `fixtures/`, and root E2E
`<kebab-name>-support.ts` helpers. Existing root helpers enter the original
dirty-file backup plan before workers start; requested helpers enter the
reconciler's write set after workers stop. Unsupported shared requests remain
unresolved even if the agent reports no findings. Product source and unrelated
package changes stay excluded. Any shared-file change triggers verification
of every runnable area, including consumers that did not request the change.
A filtered sweep verifies its changed areas and reports shared-file requests
as gaps; its report states that the full suite was not run.
Reports, original dirty-file backups, prompts, agent logs and verification
artifacts live under `.ticketry-dev/e2e-verify/<run-id>/`; earlier runs remain.
Exit codes are 0 (fully verified clean full sweep), 1 (filtered scope or
gaps/incomplete/unverified), and
2 (preflight, infrastructure or checkout-guard abort), 130 (SIGINT), and
143 (SIGTERM). Guard failures never
revert the developer's edits.

## Checkout guard

Area workers edit separate temporary checkouts that include the current dirty
contents. Their Codex sandbox grants only that worker's checkout, artifacts and
disposable stack directories; shared temporary write roots are disabled.
Each worker is checked against its exclusive write set before any edits are
published. Violations carry `areaId`, abort the sweep, and leave the source
checkout untouched by that worker. `worker-guard.json`, `worker.patch`, and `worker-output/` retain
the rejection evidence. Publication checks for intervening source edits and
stages regular-file outputs before replacing source files. The aggregate
checkout guard remains a separate check on the shared checkout.

## Disposable stacks and agents

`codex-runner.mjs` exports `runCodex({ repoDir, runDir, prompt, schema,
scratchDirs, stackDirs, timeoutMs, model, reasoningEffort, env })`. It returns
`{ status: 'complete', result, resultPath, eventsPath, stderrPath }` only for
a successful process with a schema-valid result; failures return
`{ status: 'incomplete', reason, ...paths }`. The runner grants workspace writes
and network access through `sandbox_workspace_write.network_access=true`.
`runDir` and the supplied temporary directories become additional writable roots.
It captures JSON events while running and kills the process tree on timeout
or an optional `signal` abort. Cancellation returns `cancelled: true` only
after process-tree cleanup and log capture have settled.

`createWebStackPool({ repoDir })` in `web-stack-pool.mjs` exposes `warmUp()`,
`acquire()`, and `close()`. Each acquired stack provides `url`, `adapterUrl`,
`frontendPort`, `adapterPort`, `dataDir`, `temporaryDir`, and `release()`.
Warm-up builds the adapter and hook once per pool. Each lease starts
`scripts/web-dev.mjs` with its own SQLite profile, approved disposable provider,
tmux socket, and dynamic ports, then runs the existing onboarding setup.

`createDesktopSlot()` in `desktop-slot.mjs` exposes the same lifecycle. Warm-up
uses the shared desktop acceptance build. A lease provides `port`, `webdriverUrl`,
`root`, `dataDirectory`, and `release()`. Only one instance runs at a time.
Non-macOS hosts and build failures return `status: 'unavailable'` with a reason.
Instances run from disposable `/private/tmp` installations with private tmux.

Always release leases and close their owner in `finally`. The sweep owns SIGINT/SIGTERM and shares one cancellation signal with
workers, reconciliation, verification, and stack startup. Guard rejection
cancels active agents as well as queued work. Cancellation before publication
retains output without importing it. Once publication begins, cancellation waits
for its commit boundary. `publication/manifest.json` and displaced source backups
retain recovery evidence on I/O failure; exclusive links refuse concurrent saves.
`worker-scratch/` retains ignored notes and screenshots before checkout cleanup.
The command awaits cleanup, saves an aborted/interrupted report, and preserves
the signal exit code. Standalone owners also clean up on SIGINT and SIGTERM; timeout options bound lease lifetimes. Ports 5174, 4173,
and 18787 are excluded. These tools never attach to the developer's profile.

`node scripts/e2e-verify/live-proof.mjs web` or `desktop` explicitly runs a paid
real-Codex smoke probe. It records results under `.ticketry-dev/e2e-verify/` and
returns nonzero when the agent cannot read an element. The regular test command
below uses fake executables and makes no paid calls.

On macOS, Chromium launched inside Codex's sandbox can fail at Mach-service
registration. `node scripts/e2e-verify/live-proof.mjs web --external-browser`
hosts a disposable Playwright browser on loopback and has the sandboxed agent
connect with `chromium.connect()`. Codex still uses `workspace-write` and the
same network config. This is the tested accommodation for that launch blocker.

## Guard API

Run the module tests with `npm run e2e:verify:test` (or
`node --test scripts/e2e-verify/*.test.mjs`). No app or Codex process is needed.

```js
import { snapshotCheckout, checkCheckout } from './checkout-guard.mjs';

const snapshot = await snapshotCheckout({
  repoDir,
  runDir,
  writeSets: ['docs/feature-map/example.md', 'studio/e2e/example.spec.ts'],
});
const result = await checkCheckout(snapshot);
```

Take the snapshot before launching agents. `writeSets` is the flattened union
of assigned paths: a bare path permits only that file; a trailing `/` permits
descendants of that directory. Paths are repository-relative and literal,
without glob expansion. The run directory is permitted separately. Backups of
existing dirty files in the supplied union live under `runDir/preexisting/`.
Use a fresh run directory; existing backups are never overwritten.

The snapshot is JSON-serializable and retains the initial file contents as
hashes, dirty-path flags, HEAD, staged index hash and stash count. Preserve this
same baseline across checks after each agent and at the end. A caller may use
`checkCheckout(snapshot, { writeSets })` to restrict the currently assigned
union. Include all potential writes in the initial snapshot's union so their
pre-existing contents are backed up before any agent edits them.

The result contains `fatal`, `violations`, and `changedFiles` arrays. Each
changed-file row has `path`, `change` (`created`, `modified`, or `deleted`),
`preexisting`, and `backupPath` (or `null`). Fatal entries identify changed
`head`, `indexHash`, or `stashCount`. Violations identify writes outside the
union and deletion of pre-dirty files; attribution is explicitly uncertain
between the sweep and concurrent edits. An unassigned dirty file has no backup.

The caller owns stopping agents and deciding the run's exit code. The guard
only observes Git state and writes backups; it never repairs the checkout.
It compares states at check boundaries, so transient edits or Git mutations
that are fully undone before a check cannot be detected.
