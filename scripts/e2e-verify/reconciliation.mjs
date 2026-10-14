import path from 'node:path';
import { mkdir, writeFile } from 'node:fs/promises';
import { runCodex } from './codex-runner.mjs';
import { checkContracts as defaultCheckContracts } from './preflight.mjs';
import { validateWriteSets } from './checkout-paths.mjs';
import { sharedPaths, isSharedFile } from './shared-file-policy.mjs';

const strings = { type: 'array', items: { type: 'string' } };
const resultSchema = { type: 'object', additionalProperties: false, required: ['status', 'filesChanged', 'unresolved'], properties: {
  status: { type: 'string', enum: ['updated', 'unchanged', 'incomplete'] },
  filesChanged: { type: 'array', items: { type: 'object', additionalProperties: false, required: ['path', 'reason'], properties: { path: { type: 'string' }, reason: { type: 'string' } } } },
  unresolved: strings,
} };

const explicitTarget = name => /^(?:docs\/feature-map\/[a-z0-9]+(?:-[a-z0-9]+)*\.md|studio\/e2e\/features\/[a-z0-9]+(?:-[a-z0-9]+)*\.spec\.ts)$/.test(name ?? '');
function crossTargets(inventory, areaResults) {
  const areas = Array.isArray(inventory) ? inventory : inventory.areas;
  const targets = [], unsupported = [];
  for (const row of areaResults) for (const finding of row.result?.crossAreaFindings ?? []) {
    const area = areas.find(area => area.id === finding.area);
    if (area) targets.push(area.entryPath, ...area.suitePaths);
    else if (explicitTarget(finding.area)) targets.push(finding.area);
    else unsupported.push(`Unsupported cross-area target ${finding.area}: ${finding.description}`);
  }
  return { targets: [...new Set(targets)], unsupported };
}

function sharedTargets(areaResults) {
  const targets = [], unsupported = [];
  for (const row of areaResults) for (const request of row.result?.requestedSharedFileChanges ?? []) {
    if (isSharedFile(request.path)) targets.push(request.path);
    else unsupported.push(`Unsupported shared-file target ${request.path} requested by ${row.id}: ${request.reason}`);
  }
  return { targets: [...new Set(targets)], unsupported };
}

/** Shared targets are declared before fan-out; cross-area targets become writable only after it. */
export function planReconciliationWriteSet({ inventory = [], areaResults = [], sharedHelperPaths = [], runnerRequiresPackageScripts = false } = {}) {
  const paths = new Set(sharedPaths);
  for (const name of sharedHelperPaths) if (isSharedFile(name)) paths.add(name);
  for (const name of sharedTargets(areaResults).targets) paths.add(name);
  if (runnerRequiresPackageScripts) { paths.add('package.json'); paths.add('studio/package.json'); }
  for (const suite of inventory.orphanSuites ?? []) {
    const name = typeof suite === 'string' ? suite : suite.path;
    if (!/^studio\/e2e\/features\/[a-z0-9-]+\.spec\.ts$/.test(name)) throw new Error(`Invalid orphan suite target: ${name}`);
    paths.add(name);
  }
  for (const name of crossTargets(inventory, areaResults).targets) paths.add(name);
  const writeSet = [...paths]; validateWriteSets(writeSet); return writeSet;
}

/** Invoke only once all area workers have stopped. Every pass is one bounded codex exec. */
export async function runReconciliation({ repoDir, runDir, inventory, areaResults, contracts, options = {}, environment = {},
  signal, preexisting = [], checkContracts = defaultCheckContracts, beforePass = async () => {}, afterPass = async () => {}, runnerRequiresPackageScripts = false }) {
  const writeSet = planReconciliationWriteSet({ inventory, areaResults, runnerRequiresPackageScripts });
  const cross = crossTargets(inventory, areaResults);
  const unsupported = [...cross.unsupported, ...sharedTargets(areaResults).unsupported];
  const passes = []; let after = contracts, stopped = false;
  for (let pass = 0; pass <= 2; pass++) {
    if (signal?.aborted) { stopped = true; break; }
    const passDir = path.join(runDir, 'reconciliation', `pass-${pass}`);
    const prompt = `You are the single full-sweep reconciler. All area agents have stopped. Pass ${pass} (0 is initial; 1 and 2 are repairs).\nApply requested shared-file changes, add index lines to the correct group, and document exclusions with reasons. Resolve cross-area findings and counterpart gaps. Preserve preexisting edits. Never delete preexisting paths. Never alter Git HEAD, the index, or stash state. Only edit the authorized write set. Package files, if authorized, permit runner-required script entries only. Do not change product source. Report unresolved conflicts honestly. An empty unresolved array asserts every requested shared change and cross-area finding has been resolved.\nPreexisting paths (preserve these edits): ${JSON.stringify(preexisting)}\nAuthorized write set:\n${JSON.stringify(writeSet)}\nEvidence:\n${JSON.stringify({ inventory, areaResults, ...after, previousUnresolved: passes.at(-1)?.result?.unresolved ?? [] }, null, 2)}`;
    await beforePass(writeSet);
    if (signal?.aborted) { stopped = true; break; }
    await mkdir(passDir, { recursive: true }); await writeFile(path.join(passDir, 'prompt.md'), prompt);
    const agent = await runCodex({ repoDir, runDir: passDir, prompt, schema: resultSchema, timeoutMs: options.agentTimeoutMs, model: options.model, reasoningEffort: options.effort, env: environment, signal });
    passes.push(agent);
    const permitted = await afterPass(agent);
    if (signal?.aborted) { stopped = true; break; }
    after = await checkContracts(repoDir);
    if (permitted === false) { stopped = true; break; }
    if (!after.mapViolations.length && !after.counterpartGaps.length) break;
  }
  const last = passes.at(-1);
  const complete = !signal?.aborted && passes.length > 0 && passes.every(agent => agent.status === 'complete' && agent.result.status !== 'incomplete') && !unsupported.length && !last?.result?.unresolved?.length && !after.mapViolations.length && !after.counterpartGaps.length && !stopped;
  return { status: complete ? 'complete' : 'incomplete', cancelled: !!signal?.aborted, passes, after, unresolved: { ...after, findings: [...(last?.result?.unresolved ?? []), ...unsupported] }, writeSet, crossAreaTargets: cross.targets };
}
