const describe = value => JSON.stringify(value ?? null, null, 2);
const quote = value => `'${String(value).replaceAll("'", "'\\''")}'`;

/** Render the complete area-agent task without inventing another feature registry. */
export function renderAreaPrompt({ area, writeSet, changeSignal, web, desktop, env = {}, preexisting = [], scratchDir }) {
  const command = area.suiteCommand ?? area.command ?? `node studio/scripts/run-feature-e2e.mjs --feature ${quote(area.id)}`;
  const invocation = area.manual || area.exclusion
    ? `No runnable browser suite: ${area.suite?.reason ?? area.exclusion ?? 'manual comparison'}. Report suiteRun.outcome as not-run. Manual areas compare source and map without live proof; desktop-only areas must explore the assigned desktop and report unreachable paths with evidence.`
    : Object.entries(env).map(([key, value]) => `${key}=${quote(value)}`).concat(command).join(' ');
  return `Sweep feature area ${area.id}. Update its feature-map entry and runnable suite in place, uncommitted.
Entry: ${area.entryPath}
Suite paths: ${describe(area.suitePaths)}
Surfaces: ${describe(area.surfaces)}
Exclusive write set: ${describe(writeSet)}
Scratch directory: ${scratchDir}
Pre-existing dirty files (never delete): ${describe(preexisting)}
Web stack: ${describe(web)}
Desktop slot/session: ${describe(desktop)}
Private suite environment: ${describe(env)}
Exact single-feature suite command: ${invocation}
Change signal: ${describe(changeSignal)}
The change signal is only a focus hint: still explore live capabilities absent from the map.

Read docs/feature-map/README.md for the entry contract and proof rules. Cover success, cancel, error, empty and persistence paths you can reach. Verify side effects through visible controls and a reload or restart round-trip. Name each unreachable path and its reason.

Agent rules:
- Edit only files in your exclusive write set. Put scratch scripts, screenshots and notes in your scratch directory. Never edit product code, GraphQL contracts, Rust, generated files, package manifests or lockfiles.
- Never run state-changing git commands: no commit, no stash, no reset, no checkout or restore, no add or rm, no rebase or merge, and no branch changes.
- Drive the production user path on your assigned disposable stack only. Never use 127.0.0.1:5174, the default e2e ports, or any real data directory.
- For browser exploration, use the target repository's Playwright module and connect with chromium.connect(web.browserEndpoint), using the browserEndpoint shown in the assigned Web stack above. Do not launch Chromium inside the sandbox. Create a fresh context for your exploration, navigate to the assigned web URL, and close your context and disconnect when finished. If the assigned browser endpoint is missing or unreachable, record that limitation rather than launch a replacement browser.
- Only claim proof from the current run against the current source and assigned stack. Earlier runs and stale screenshots or reports are background context, never current verification. A sourceChanged result invalidates browser acceptance provenance; report affected paths as unverified and rerun on current source before claiming verification.
- Decide discrepancies using code, tests and history. If the product changed intentionally, update the entry and suite to match. If it looks broken, never encode a defect as expected behavior and never add skipped or fixme tests. Record suspected defects with evidence and mark affected sub-features in the entry's Verifying section as lacking runnable proof, with the reason.
- For runnable areas, your suite must pass on your stack before finishing, except for cases blocked by a recorded suspected defect, which you must not add. Desktop-only browser exclusions still require the assigned desktop exploration; they do not require an impossible browser suite or receive a manual exemption.
- Do not delete any file with pre-existing uncommitted changes. Report needed deletions instead.
- Area-local helpers belong in the area's suite files. Request changes to shared helpers, fixtures, index, exclusions or registry using requestedSharedFileChanges; do not edit them.
- If the desktop slot is unavailable, still verify web behavior and report each desktop sub-feature as unreachable/unverified with the slot's reason. Never claim desktop verification without its assigned slot.
- Manual areas receive code-and-map comparison only, without a stack or claimed live proof.

Return only JSON matching the supplied output schema. Use status updated, unchanged, or incomplete. Include filesChanged with path/reason; subFeatures added/updated/removed; casesChanged added/updated; suiteRun command/outcome; suspectedDefects description/evidence; unreachablePaths path/reason; crossAreaFindings area/description/evidence; requestedSharedFileChanges path/reason. Empty collections are valid. Partial or timed-out work is incomplete; never call it complete.`;
}
