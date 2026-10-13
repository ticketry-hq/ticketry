import { spawn } from 'node:child_process';
import { createWriteStream } from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { finished } from 'node:stream/promises';
import { resolve, join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { captureProcessTree, signalProcessTree, waitProcessTree } from './process-tree.mjs';

async function invoke(command, repoDir, env, directory, timeoutMs, signal) {
  if (signal?.aborted) return { exitCode: 1, timedOut: false, cancelled: true };
  const stdout = createWriteStream(join(directory, 'stdout.log'));
  const stderr = createWriteStream(join(directory, 'stderr.log'));
  const flush = Promise.all([finished(stdout), finished(stderr)]); flush.catch(() => {});
  const child = spawn(command[0], command.slice(1), { cwd: repoDir, env, detached: process.platform !== 'win32', stdio: ['ignore', 'pipe', 'pipe'] });
  child.stdout.pipe(stdout); child.stderr.pipe(stderr);
  let error, timedOut = false, cancelled = false, termination;
  child.once('error', value => { error = value.message; });
  const terminate = () => {
    termination ??= captureProcessTree(child.pid).then(async tree => { signalProcessTree(tree, 'SIGKILL'); await waitProcessTree(tree); });
    termination.catch(() => child.kill('SIGKILL'));
  };
  const abort = () => { cancelled = true; terminate(); };
  signal?.addEventListener('abort', abort, { once: true });
  if (signal?.aborted) abort();
  const timer = setTimeout(() => { timedOut = true; terminate(); }, timeoutMs);
  const code = await new Promise(resolve => child.once('close', resolve));
  clearTimeout(timer);
  signal?.removeEventListener('abort', abort);
  try { await termination; await flush; } catch (failure) { error = failure.message; }
  return { exitCode: code ?? 1, timedOut, cancelled, ...(error ? { error } : {}) };
}

/** Consume I3/I5 selection, command and result contracts; no parallel registry. */
async function verifySelection({ repoDir, area, env = {}, artifactDir, timeoutMs = 45 * 60_000, signal }) {
  signal?.throwIfAborted();
  const load = path => import(pathToFileURL(resolve(repoDir, path)).href);
  const { deriveFeatureRegistry } = await load('studio/src/test/feature-map/featureSuites.mjs');
  const registry = deriveFeatureRegistry(resolve(repoDir, 'docs/feature-map'), resolve(repoDir, 'studio/e2e'), repoDir);
  const feature = registry.features.find(feature => feature.id === area?.id);
  if (area && !feature) throw new Error(`Unknown feature: ${area.id}`);
  if (feature?.suite?.exclusion) return { status: 'manual', exitCode: 1, counts: {}, problems: [feature.suite.reason ?? feature.suite.exclusion], artifacts: [], filtered: true };
  const ports = [env.TICKETRY_E2E_FRONTEND_PORT, env.TICKETRY_E2E_ADAPTER_PORT].map(Number);
  if (ports.some(port => !Number.isInteger(port) || port < 1 || port > 65535 || [5174, 4173, 18787].includes(port)) || ports[0] === ports[1]) throw new Error('Verification requires two distinct private ports; never ports 5174, 4173 or 18787');
  const { selectFeatures, planInvocations } = await load('studio/scripts/feature-e2e/selection.mjs');
  const { buildPlaywrightCommand } = await load('studio/scripts/run-feature-e2e.mjs');
  const { analyzeFeatureResults } = await load('studio/scripts/feature-e2e/results.mjs');
  const { sourceHashes } = await load('studio/scripts/feature-e2e/provenance.mjs');
  const beforeHashes = JSON.stringify(sourceHashes(repoDir));
  const { createPlaywrightProfile, cleanupPlaywrightProfile } = await load('studio/scripts/playwright-profile.mjs');
  const selection = selectFeatures(registry, area ? ['--feature', area.id] : [], { edition: env.TICKETRY_EDITION ?? process.env.TICKETRY_EDITION ?? 'pocock' });
  const invocations = [], reports = {}, artifacts = [];
  for (const plan of planInvocations(selection)) {
    if (signal?.aborted) break;
    const directory = join(resolve(artifactDir), plan.id); await mkdir(directory, { recursive: true });
    const command = buildPlaywrightCommand(plan);
    await writeFile(join(directory, 'command.json'), JSON.stringify(command, null, 2) + '\n');
    const invocation = { ...plan, artifactDirectory: directory, command };
    const profile = createPlaywrightProfile();
    try {
      const ownedEnv = { ...process.env, ...env, TICKETRY_E2E_ARTIFACT_DIR: directory, TICKETRY_E2E_DATA_DIR: profile.dataDirectory, TICKETRY_E2E_PROVIDER_DIR: profile.providerDirectory };
      delete ownedEnv.TICKETRY_E2E_EXTERNAL_SERVER;
      if (!Object.hasOwn(env, 'PW_TEST_CONNECT_WS_ENDPOINT')) delete ownedEnv.PW_TEST_CONNECT_WS_ENDPOINT;
      Object.assign(invocation, await invoke(command, repoDir, ownedEnv, directory, timeoutMs, signal));
    }
    finally { invocation.cleanup = cleanupPlaywrightProfile(profile); }
    invocations.push(invocation);
    const reportPath = join(directory, 'results.json'); artifacts.push(reportPath);
    try { reports[plan.id] = JSON.parse(await readFile(reportPath, 'utf8')); } catch { /* I5 analyzer reports absent evidence as failure. */ }
  }
  const sourceChanged = beforeHashes !== JSON.stringify(sourceHashes(repoDir));
  const result = analyzeFeatureResults({ manifest: { sourceChanged, interrupted: !!signal?.aborted || invocations.some(invocation => invocation.timedOut || invocation.cancelled), selection: { featureIds: selection.features.map(f => f.id), caseIds: selection.cases.map(c => c.id), complete: !area && selection.complete === true, skippedByEdition: selection.skippedByEdition }, invocations }, registry, reports });
  const successful = !signal?.aborted && !sourceChanged && result.successful && (area || result.verified === true) && !invocations.some(invocation => invocation.timedOut || invocation.cancelled || invocation.error);
  const selectedCaseIds = new Set(selection.cases.map(item => item.id));
  const cases = result.cases.filter(item => selectedCaseIds.has(item.id));
  return { status: signal?.aborted ? 'interrupted' : successful ? 'verified' : 'failed', cancelled: !!signal?.aborted, exitCode: successful ? 0 : 1, complete: !signal?.aborted && !area && result.verified === true, sourceChanged, counts: result.totals, cases, skippedByEdition: selection.skippedByEdition ?? { features: [], cases: [] }, problems: result.problems, invocations, artifacts, filtered: !!area };
}

/** Verify a selected area's I5 suite using the derived registry. */
export function verifyArea(options) { return verifySelection(options); }

/** Full I5 selection retains the delivered runner's isolation and provenance. */
export function verifyFullSuite(options) { return verifySelection({ ...options, area: undefined }); }

/** Run the independent Studio test gate even when browser verification fails. */
export async function verifyStudioTests({ repoDir, env = {}, artifactDir, timeoutMs = 45 * 60_000, signal }) {
  const directory = resolve(artifactDir);
  await mkdir(directory, { recursive: true });
  const command = ['bun', 'run', '--cwd', 'studio', 'test'];
  const commandPath = join(directory, 'command.json');
  await writeFile(commandPath, JSON.stringify(command, null, 2) + '\n');
  const result = await invoke(command, repoDir, { ...process.env, ...env }, directory, timeoutMs, signal);
  const passed = result.exitCode === 0 && !result.error && !result.timedOut && !result.cancelled;
  return { ...result, status: result.cancelled ? 'interrupted' : passed ? 'passed' : 'failed', command, artifacts: [commandPath, join(directory, 'stdout.log'), join(directory, 'stderr.log')] };
}
