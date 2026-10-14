import path from 'node:path';
import { createSweepCancellation } from './sweep-cancellation.mjs';
import { mkdir, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { createBrowserBridge } from './browser-bridge.mjs';
import { randomUUID } from 'node:crypto';
import { parseArguments } from './arguments.mjs';
import { loadInventory, selectSweepInventory, expandFullInventory } from './inventory.mjs';
import { resolveEditionBuild } from '../../studio/scripts/edition-build-policy.mjs';
import { computeWriteSets } from './write-sets.mjs';
import { computeChangeSignal } from './change-signal.mjs';
import { preflight, checkContracts } from './preflight.mjs';
import { verifyArea, verifyFullSuite, verifyStudioTests } from './verification.mjs';
import { snapshotCheckout, checkCheckout } from './checkout-guard.mjs';
import { createAreaWorkspace } from './area-workspace.mjs';
import { createWebStackPool } from './web-stack-pool.mjs';
import { createDesktopSlot } from './desktop-slot.mjs';
import { selectAvailablePort } from './ports.mjs';
import { areaResultSchema } from './area-result.mjs';
import { renderAreaPrompt } from './area-prompt.mjs';
import { writeReport, determineExitCode } from './report.mjs';
import { planReconciliationWriteSet, runReconciliation } from './reconciliation.mjs';
import { discoverSharedHelpers, isSharedFile } from './shared-file-policy.mjs';

/** Public command seam. Only external process/stack boundaries are replaceable in tests. */
export async function runSweep(argv, { repoDir = process.cwd(), services = {}, signal: externalSignal } = {}) {
  const started = Date.now();
  const cancellation = createSweepCancellation(externalSignal);
  const { signal } = cancellation;
  repoDir = path.resolve(repoDir);
  const runDir = path.join(repoDir, '.ticketry-dev/e2e-verify', `${new Date().toISOString().replaceAll(':', '-')}-${randomUUID()}`);
  const api = { preflight, loadInventory, checkContracts, verifyArea, verifyFullSuite, verifyStudioTests, createWebStackPool, createDesktopSlot, createBrowserBridge, environment: process.env, ...services };
  const report = { scope: { kind: 'filtered', areas: [] }, model: 'Codex configuration default', concurrency: 3, durationMs: 0,
    areas: [], baseline: { status: 'not-run', mapViolations: [], counterpartGaps: [] }, after: { status: 'not-run', mapViolations: [], counterpartGaps: [] },
    verification: [], changedFiles: [], guard: { fatal: [], violations: [] }, manualAreas: [], unverifiedDesktop: [] };
  let snapshot, pool, slot, options, aborted = false;
  function abort(reason) {
    aborted = true;
    report.abortReason ??= reason;
    cancellation.abort(new Error(reason));
  }
  const assigned = [];
  // Keep even not-yet-bound suite ports distinct across concurrent agents.
  const suitePorts = new Set();
  let portAllocation = Promise.resolve();
  function privateEnvironment(artifactDir) {
    const allocation = portAllocation.then(() => allocatePorts(artifactDir));
    portAllocation = allocation.catch(() => {});
    return allocation;
  }
  async function allocatePorts(artifactDir) {
    const frontend = await selectAvailablePort({ excludedPorts: [...suitePorts] });
    suitePorts.add(frontend);
    const adapter = await selectAvailablePort({ excludedPorts: [...suitePorts] });
    suitePorts.add(adapter);
    return { TICKETRY_EDITION: report.edition, TICKETRY_E2E_FRONTEND_PORT: String(frontend), TICKETRY_E2E_ADAPTER_PORT: String(adapter), TICKETRY_E2E_ARTIFACT_DIR: artifactDir };
  }
  const progress = services.progress ?? (line => console.log(`[e2e:verify] ${line}`));
  async function guard() {
    if (!snapshot) return;
    let observed;
    try { observed = await checkCheckout(snapshot, { writeSets: assigned }); }
    catch (error) { abort(`Checkout guard failed: ${error.message}`); throw error; }
    report.changedFiles = observed.changedFiles;
    const unique = rows => [...new Map(rows.map(row => [JSON.stringify(row), row])).values()];
    report.guard = { fatal: unique([...report.guard.fatal, ...observed.fatal]), violations: unique([...report.guard.violations, ...observed.violations]) };
    if (observed.fatal.length || observed.violations.length) abort('Checkout guard rejected changed Git state or unauthorized writes');
  }
  try {
    signal.throwIfAborted();
    options = parseArguments(argv);
    const editionBuild = resolveEditionBuild(api.environment);
    api.environment = editionBuild.environment;
    report.edition = editionBuild.edition;
    progress(editionBuild.description);
    Object.assign(report, { model: options.model ?? report.model, concurrency: options.concurrency });
    report.scope.areas = options.features;
    const full = options.features.length === 0;
    report.scope.kind = full ? 'full' : 'filtered';
    // Inventory resolution precedes any agent or stack startup, including unknown-id rejection.
    const inventory = await api.loadInventory(repoDir).catch(error => {
      if (error.code === 'ERR_MODULE_NOT_FOUND') throw new Error(`Preflight: missing delivered feature-map/suite interfaces; integrate CODING-2679 and CODING-2685 into this checkout. ${error.message}`);
      throw error;
    });
    let { areas } = selectSweepInventory(inventory, { edition: report.edition, features: options.features });
    progress('Preflight');
    report.baseline = { ...await api.preflight({ repoDir, signal }), status: 'checked' };
    const expanded = full ? await expandFullInventory(repoDir, inventory, report.baseline) : { areas, orphanSuites: [], newAreas: [] };
    const selection = selectSweepInventory(expanded.areas, { edition: report.edition });
    areas = selection.areas;
    report.skippedByEdition = selection.skipped;
    report.inventory = expanded;
    progress(`Scope: ${areas.map(area => area.id).join(', ')}; planned agents: ${areas.length + (full ? 1 : 0)}; model: ${report.model}; concurrency: ${options.concurrency}`);
    report.scope.areas = areas.map(area => area.id);
    const planned = computeWriteSets(areas, path.relative(repoDir, runDir).split(path.sep).join("/"));
    const shared = full ? planReconciliationWriteSet({ inventory: expanded, sharedHelperPaths: await discoverSharedHelpers(repoDir) }) : [];
    snapshot = await snapshotCheckout({ repoDir, runDir, writeSets: [...planned.flatMap(area => area.writeSet), ...shared, ...(full ? ['docs/feature-map/', 'studio/e2e/features/'] : [])] });
    await mkdir(runDir, { recursive: true });
    await writeFile(path.join(runDir, 'checkout-snapshot.json'), JSON.stringify(snapshot, null, 2));
    signal.throwIfAborted();
    const live = planned.some(area => !area.manual && area.surfaces.includes('browser'));
    if (live) pool = api.createWebStackPool({ repoDir, signal, environment: api.environment });
    if (planned.some(area => !area.manual && area.surfaces.includes('desktop'))) slot = api.createDesktopSlot({ signal, environment: api.environment, timeoutMs: Math.min(2_147_483_647, options.agentTimeoutMs + 90_000) });
    progress('Warm disposable stacks');
    await Promise.all([pool?.warmUp(), slot?.warmUp()]);
    signal.throwIfAborted();
    let next = 0;
    async function processArea(area) {
      const areaStarted = Date.now();
      const row = { id: area.id, status: 'incomplete', manual: area.manual, browserSuiteExcluded: Boolean(area.exclusion) };
      report.areas.push(row);
      assigned.push(...area.writeSet);
      const areaDir = path.join(runDir, 'areas', area.id);
      let web, desktop, browser, workspace;
      progress(`${area.id}: started`);
      try {
        signal.throwIfAborted();
        await mkdir(areaDir, { recursive: true });
        workspace = await createAreaWorkspace({ repoDir, runDir: areaDir, area, signal });
        if (!area.manual && area.surfaces.includes('browser')) {
          signal.throwIfAborted();
          web = await pool.acquire();
          signal.throwIfAborted();
          browser = await api.createBrowserBridge({ repoDir, signal });
        }
        if (!area.manual && area.surfaces.includes('desktop')) {
          signal.throwIfAborted();
          desktop = await slot.acquire();
          row.desktop = { status: desktop.status, reason: desktop.reason };
          if (desktop.status === 'unavailable') report.unverifiedDesktop.push({ id: area.id, reason: desktop.reason, subFeatures: area.subFeatures });
        }
        if (area.manual) report.manualAreas.push({ id: area.id, reason: area.suite?.reason ?? 'Manual by design: code-and-map comparison' });
        // Suite ports are independent from exploration leases.
        const env = await privateEnvironment(path.join(areaDir, 'suite-artifacts'));
        if (browser) env.PW_TEST_CONNECT_WS_ENDPOINT = browser.browserEndpoint;
        const changeSignal = { ...await computeChangeSignal(repoDir, area), ...(area.unmappedFolder ? { unmappedFolder: area.unmappedFolder } : {}) };
        const suiteScript = fileURLToPath(new URL('./run-area-suite.mjs', import.meta.url));
        const quotedScript = "'" + suiteScript.replaceAll("'", "'\"'\"'") + "'";
        area.suiteCommand = `node ${quotedScript} --feature ${area.id}`;
        const prompt = renderAreaPrompt({ area, writeSet: area.writeSet, changeSignal, web: web ? {url:web.url,adapterUrl:web.adapterUrl,dataDir:web.dataDir,browserEndpoint:browser.browserEndpoint} : undefined,
          desktop: desktop ? {status:desktop.status,reason:desktop.reason,webdriverUrl:desktop.webdriverUrl,port:desktop.port,dataDirectory:desktop.dataDirectory} : undefined, env,
          preexisting: snapshot.dirtyPaths.filter(name => area.writeSet.some(allowed => allowed.endsWith('/') ? name.startsWith(allowed) : name === allowed)), scratchDir: area.scratchDir });
        await writeFile(path.join(areaDir, 'prompt.md'), prompt);
        signal.throwIfAborted();
        const agent = await workspace.run({ signal, runDir: areaDir, prompt, schema: areaResultSchema,
          stackDirs: [web?.temporaryDir, desktop?.root].filter(Boolean),
          timeoutMs: options.agentTimeoutMs, model: options.model, reasoningEffort: options.effort, env: { ...api.environment, ...env } });
        Object.assign(row, { status: agent.status === 'complete' ? agent.result.status : 'incomplete', result: agent.result, reason: agent.reason,
          artifacts: [agent.resultPath, agent.eventsPath, agent.stderrPath] });
        signal.throwIfAborted();
        let owned;
        try { owned = await workspace.publish({ signal }); }
        catch (error) {
          if (!signal.aborted) {
            report.guard.fatal.push({ kind: 'worker-guard', areaId: area.id, message: error.message });
            abort(`${area.id}: worker validation or publication failed`);
          }
          throw error;
        }
        row.workerGuard = owned;
        row.artifacts.push(path.join(areaDir, 'worker-guard.json'), path.join(areaDir, 'worker.patch'));
        report.guard.fatal.push(...owned.fatal);
        report.guard.violations.push(...owned.violations);
        if (owned.fatal.length || owned.violations.length) {
          row.status = 'incomplete';
          row.reason = 'Worker checkout guard rejected unauthorized edits';
          abort(`${area.id}: exclusive write-set violation`);
        }
        await guard();

      } catch (error) {
        row.status = 'incomplete';
        row.reason = error.message;
        row.infrastructureFailure = !signal.aborted; // Isolated area failure must not stop queued areas.
      } finally {
        const released = await Promise.allSettled([workspace?.close(), browser?.release(), web?.release(), desktop?.release?.()]);
        for (const value of released) if (value.status === 'rejected') {
          row.cleanupError = value.reason.message;
          abort(`${area.id}: cleanup failed: ${value.reason.message}`);
        }
        try { await guard(); } catch (error) {
          abort(`Checkout guard failed: ${error.message}`);
        }
        row.durationMs = Date.now() - areaStarted;
        progress(`${area.id}: ${row.status} after ${row.durationMs}ms${row.reason ? ` (${row.reason})` : ''}`);
      }
    }
    const workers = await Promise.allSettled(Array.from({ length: Math.min(options.concurrency, planned.length) }, async () => {
      while (!signal.aborted && next < planned.length) await processArea(planned[next++]);
    }));
    for (const worker of workers) if (worker.status === 'rejected') {
      abort(`Area worker failed: ${worker.reason.message}`);
    }
    for (const area of planned.slice(next)) report.areas.push({ id: area.id, status: 'incomplete', reason: 'Not started because run aborted' });
    // All area edits have stopped before source provenance and authoritative checks.
    await guard();
    if (full && !signal.aborted) {
      progress('Reconcile shared files and cross-area findings');
      report.reconciliation = await runReconciliation({ signal, repoDir, runDir: path.join(runDir, 'reconciler'), inventory: expanded,
        preexisting: snapshot.dirtyPaths, areaResults: report.areas, contracts: report.baseline, options, environment: api.environment,
        checkContracts: api.checkContracts,
        beforePass: async writeSet => { assigned.push(...writeSet); },
        afterPass: async () => { await guard(); return !signal.aborted; },
      });
      await guard();
    }
    let verificationAreas = planned;
    if (full && !signal.aborted) {
      try { verificationAreas = selectSweepInventory(await api.loadInventory(repoDir), { edition: report.edition }).areas; }
      catch (error) { report.verification.push({ status: 'failed', error: error.message, counts: {}, artifacts: [] }); }
    }
    // Shared helpers can have consumers beyond the requesting areas. Verify every runnable area.
    const sharedChanged = report.changedFiles.some(file => isSharedFile(file.path));
    if (!signal.aborted) for (const area of verificationAreas) {
      const row = report.areas.find(row => row.id === area.id) ?? { id: area.id };
      if (area.manual || area.exclusion || (!sharedChanged && !report.changedFiles.some(file => [area.entryPath, ...area.suitePaths].includes(file.path)))) continue;
      progress(`${area.id}: authoritative verification`);
      const artifactDir = path.join(runDir, 'areas', area.id, 'verification');
      const env = await privateEnvironment(artifactDir);
      try { row.verification = await api.verifyArea({ signal, repoDir, area, env, artifactDir }); }
      catch (error) { row.verification = { status: 'failed', error: error.message, counts: {}, artifacts: [] }; }
      report.verification.push({ areaId: area.id, ...row.verification });
      await guard();
      if (signal.aborted) break;
    }
    if (!signal.aborted) {
      progress('Check map and suite counterparts');
      report.after = { ...await api.checkContracts(repoDir), status: 'checked' };
    }
    if (full && !signal.aborted) {
      report.fullVerification = {};
      for (const [key, verify] of [['suite', api.verifyFullSuite], ['studioTest', api.verifyStudioTests]]) {
        progress(`Full verification: ${key}`);
        const artifactDir = path.join(runDir, 'full-verification', key);
        const env = await privateEnvironment(artifactDir);
        try { report.fullVerification[key] = await verify({ signal, repoDir, env, artifactDir }); }
        catch (error) { report.fullVerification[key] = { status: 'failed', error: error.message, counts: {}, artifacts: [] }; }
        await guard();
        if (signal.aborted) break;
      }
    }
  } catch (error) { abort(error.message); }
  finally {
    const cleanup = await Promise.allSettled([pool?.close(), slot?.close()]);
    for (const value of cleanup) if (value.status === 'rejected') { abort(`Stack cleanup failed: ${value.reason.message}`); }
    try { await guard(); } catch (error) { abort(`Checkout guard failed: ${error.message}`); }
  }
  function finalizeReport() {
    report.durationMs = Date.now() - started;
    report.interrupted = cancellation.interrupted;
    report.signal = cancellation.userSignal;
    report.aborted = signal.aborted;
    if (report.interrupted) report.abortReason = `Sweep interrupted${report.signal ? ` by ${report.signal}` : ''}`;
    report.exitCode = cancellation.exitCode ?? (aborted ? 2 : determineExitCode(report));
  }
  // A signal may arrive while report I/O is in flight. Persist that final state
  // before disposing the signal listeners and returning the command's exit code.
  async function persistFinalReport() {
    let persisted;
    do {
      finalizeReport();
      persisted = report.exitCode;
      await writeReport({ runDir, report });
      finalizeReport();
    } while (report.exitCode !== persisted);
  }
  try {
    await persistFinalReport();
    const announcedExit = report.exitCode;
    progress(`Exit ${report.exitCode}; report: ${path.join(runDir, 'report.md')}`);
    finalizeReport();
    if (report.exitCode !== announcedExit) await persistFinalReport();
    return { exitCode: report.exitCode, report, runDir };
  } finally { cancellation.dispose(); }
}
