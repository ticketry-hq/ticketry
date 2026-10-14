import test from 'node:test';
import assert from 'node:assert/strict';
import { runSweep } from './orchestrator.mjs';
import { fullSweepFixture } from './full-sweep-fixture.mjs';
import { readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

function peak(events, start, stop) {
  let active = 0, maximum = 0;
  for (const event of events) {
    if (event.kind === start) active++;
    if (event.kind === stop) active--;
    assert.ok(active >= 0, `${stop} must follow ${start}`);
    maximum = Math.max(maximum, active);
  }
  assert.equal(active, 0);
  return maximum;
}

for (const helperName of ['module-manager-support.ts', 'agent-launch-support.ts']) {
test(`two areas reconcile ${helperName}, preserve its original dirty backup, and verify all consuming suites`, async t => {
  const helper = `studio/e2e/${helperName}`;
  const request = { requestedSharedFileChanges: [{ path: helper, reason: 'Both suites need the repaired shared value' }] };
  const suite = `import test from 'node:test'; import assert from 'node:assert/strict'; import { value } from '../${helperName}'; test('shared repair is visible', () => assert.equal(value, 'repaired'));\n`;
  const f = await fullSweepFixture(t, {
    count: 3,
    configureAreas: areas => areas.map(area => ({ ...area, suitePaths: [`studio/e2e/features/${area.id}.spec.ts`] })),
    files: { [helper]: "export const value = 'baseline';\n", 'studio/e2e/features/area-0.spec.ts': suite, 'studio/e2e/features/area-1.spec.ts': suite, 'studio/e2e/features/area-2.spec.ts': suite },
    results: { 'area-0': request, 'area-1': request },
    writes: { reconciler: { [helper]: "export const value = 'repaired';\n" } },
  });
  const original = "export const value = 'developer edit';\n";
  await writeFile(path.join(f.repoDir, helper), original);
  f.services.verifyArea = async ({ repoDir, area }) => {
    execFileSync(process.execPath, ['--test', ...area.suitePaths], { cwd: repoDir, stdio: 'pipe' });
    return { status: 'verified', exitCode: 0, counts: { pass: 1 }, artifacts: [] };
  };
  const out = await runSweep([], f);
  assert.equal(out.exitCode, 0, JSON.stringify(out.report));
  const changed = out.report.changedFiles.find(file => file.path === helper);
  assert.equal(changed.preexisting, true);
  assert.equal(await readFile(changed.backupPath, 'utf8'), original);
  assert.equal(await readFile(path.join(f.repoDir, helper), 'utf8'), "export const value = 'repaired';\n");
  assert.deepEqual(out.report.verification.map(row => [row.areaId, row.status]).sort(), [['area-0', 'verified'], ['area-1', 'verified'], ['area-2', 'verified']]);
  assert.deepEqual(out.report.guard.violations, []);
  assert.ok(out.report.reconciliation.writeSet.includes(helper));
});
}

test('unsupported shared requests stay unresolved even when the reconciler claims no findings', async t => {
  const targets = ['studio/src/features/settings/model.ts', 'package.json', 'studio/package.json', 'studio/e2e/unrelated.ts', 'studio/e2e/helpers/../../../package.json'];
  const f = await fullSweepFixture(t, {
    count: 1,
    results: { 'area-0': { requestedSharedFileChanges: targets.map(path => ({ path, reason: 'unsupported requested repair' })) } },
  });
  const out = await runSweep([], f);
  assert.equal(out.exitCode, 1);
  assert.equal(out.report.reconciliation.status, 'incomplete');
  assert.deepEqual(out.report.reconciliation.passes[0].result.unresolved, []);
  for (const target of targets) {
    assert.ok(!out.report.reconciliation.writeSet.includes(target));
    assert.ok(out.report.reconciliation.unresolved.findings.some(finding => finding.includes(target) && finding.includes('unsupported requested repair')));
  }
  assert.deepEqual(out.report.changedFiles, []);
  assert.deepEqual(out.report.guard.violations, []);
});

test('full sweep bounds fan-out, owns distinct stacks and ports, then reconciles released areas', async t => {
  const f = await fullSweepFixture(t);
  const out = await runSweep(['--concurrency', '2'], f);
  assert.equal(out.exitCode, 0, JSON.stringify(out.report));
  const events = await f.events();
  const areaEvents = events.filter(event => event.id !== 'reconciler');
  assert.equal(peak(areaEvents, 'agent-start', 'agent-stop'), 2);
  assert.equal(peak(events, 'web-acquire', 'web-release'), 2);
  const starts = events.filter(event => event.kind === 'agent-start' && event.id !== 'reconciler');
  assert.equal(starts.length, 4);
  assert.equal(new Set(starts.flatMap(event => [event.env.frontend, event.env.adapter])).size, 8);
  assert.equal(new Set(starts.map(event => JSON.parse(event.prompt.match(/^Web stack: ([\s\S]*?)\nDesktop slot/m)[1]).url)).size, 4);
  const reconcile = events.findIndex(event => event.kind === 'agent-start' && event.id === 'reconciler');
  assert.ok(reconcile > 0);
  assert.equal(events.filter(event => event.id === 'reconciler' && event.kind === 'agent-start').length, 1);
  assert.equal(events.slice(reconcile).some(event => event.kind === 'web-release' || (event.kind === 'agent-stop' && event.id !== 'reconciler')), false);
  assert.equal(out.report.fullVerification.suite.status, 'verified');
  assert.equal(out.report.fullVerification.studioTest.status, 'passed');
});

test('parallel full sweep serializes real disposable desktop installations', async t => {
  const f = await fullSweepFixture(t, { count: 3, desktop: true });
  const out = await runSweep(['--concurrency', '3'], f);
  assert.equal(out.exitCode, 0);
  const events = await f.events();
  assert.equal(peak(events, 'desktop-acquire', 'desktop-release'), 1);
  assert.equal(events.filter(event => event.kind === 'desktop-acquire').length, 3);
  assert.equal(new Set(events.filter(event => event.kind === 'desktop-acquire').map(event => event.id)).size, 3);
  const reconcile = events.findIndex(event => event.kind === 'agent-start' && event.id === 'reconciler');
  assert.equal(events.slice(reconcile).some(event => event.kind === 'desktop-release'), false);
});

for (const failure of ['fail', 'timeout', 'stack']) {
  test(`full sweep continues queued areas after isolated ${failure} failure`, async t => {
    const f = await fullSweepFixture(t, { count: 3, behavior: failure === 'stack' ? {} : { 'area-0': failure }, acquireFailure: failure === 'stack' });
    const out = await runSweep(['--concurrency', '1', '--agent-timeout', '0.1'], f);
    assert.equal(out.exitCode, 1);
    assert.equal(out.report.areas[0].status, 'incomplete');
    assert.equal(out.report.areas[1].status, 'unchanged');
    assert.equal(out.report.areas[2].status, 'unchanged');
    if (failure === 'timeout') assert.match(out.report.areas[0].reason, /timeout/);
    if (failure === 'stack') assert.match(out.report.areas[0].reason, /stack acquisition failed/);
    const events = await f.events();
    assert.deepEqual(events.filter(event => event.kind === 'agent-start' && event.id !== 'reconciler').map(event => event.id), failure === 'stack' ? ['area-1', 'area-2'] : ['area-0', 'area-1', 'area-2']);
    assert.equal(events.filter(event => event.kind === 'agent-start' && event.id === 'reconciler').length, 1);
    const timeoutPid = failure === 'timeout' ? events.find(event => event.kind === 'agent-start' && event.id === 'area-0').pid : null;
    if (timeoutPid) assert.throws(() => process.kill(timeoutPid, 0), { code: 'ESRCH' });
  });
}

test('full sweep creates an area and conventional files for the I2 unmapped folder', async t => {
  const f = await fullSweepFixture(t, {
    count: 1,
    desktop: true,
    refreshedInventory: areas => [...areas, { ...areas[0], id: 'new-panel', entryPath: 'docs/feature-map/new-panel.md', suitePaths: ['studio/e2e/features/new-panel.spec.ts'] }],
    baseline: { mapViolations: [{ code: 'coverage', path: 'studio/src/features/newPanel', message: 'Code area is neither mapped nor excluded with a reason' }], counterpartGaps: [] },
    writes: { 'new-panel': { 'docs/feature-map/new-panel.md': 'new entry\n', 'studio/e2e/features/new-panel.spec.ts': 'new suite\n' } },
  });
  const out = await runSweep(['--concurrency', '2'], f);
  assert.equal(out.exitCode, 0, JSON.stringify(out.report));
  assert.deepEqual(out.report.inventory.newAreas, ['new-panel']);
  assert.deepEqual(out.report.scope.areas, ['area-0', 'new-panel']);
  const events = await f.events();
  const created = events.find(event => event.kind === 'agent-start' && event.id === 'new-panel');
  assert.ok(created);
  assert.match(created.prompt, /studio\/src\/features\/newPanel/);
  assert.match(created.prompt, /docs\/feature-map\/new-panel\.md/);
  assert.match(created.prompt, /studio\/e2e\/features\/new-panel\.spec\.ts/);
  assert.deepEqual(out.report.changedFiles.map(file => file.path).sort(), ['docs/feature-map/new-panel.md', 'studio/e2e/features/new-panel.spec.ts']);
  assert.equal(out.report.verification.find(item => item.areaId === 'new-panel').status, 'verified');
  assert.deepEqual(out.report.guard.violations, []);
});

test('full sweep assigns named orphan suites to the area and unknown suites to the reconciler', async t => {
  const named = 'studio/e2e/features/area-0.spec.ts';
  const unknown = 'studio/e2e/features/unknown.spec.ts';
  const f = await fullSweepFixture(t, {
    count: 1,
    files: {
      [named]: 'original named suite\n', [unknown]: 'original unknown suite\n',
      'studio/src/test/feature-map/featureSuites.mjs': `export function deriveFeatureRegistry(){return {suites:[{path:${JSON.stringify(named)},declarations:[{id:'area-0'}]},{path:${JSON.stringify(unknown)},declarations:[{id:'unknown'}]}]};}`,
    },
    refreshedInventory: areas => [{ ...areas[0], suitePaths: [named] }],
    baseline: { mapViolations: [], counterpartGaps: [named, unknown].map(path => ({ rule: 2, path, message: `${path}: rule 2: orphan suite ${path}; missing map entry` })) },
    writes: { 'area-0': { [named]: 'repaired named suite\n' }, reconciler: { [unknown]: 'repaired unknown suite\n' } },
  });
  const { writeFile, readFile } = await import('node:fs/promises');
  const path = await import('node:path');
  await writeFile(path.join(f.repoDir, named), 'preexisting named edit\n');
  const out = await runSweep([], f);
  assert.equal(out.exitCode, 0, JSON.stringify(out.report));
  assert.deepEqual(out.report.inventory.orphanSuites, [{ path: named, areaId: 'area-0' }, { path: unknown, areaId: null }]);
  const events = await f.events();
  const areaPrompt = events.find(event => event.kind === 'agent-start' && event.id === 'area-0').prompt;
  assert.deepEqual(JSON.parse(areaPrompt.match(/^Exclusive write set: ([\s\S]*?)\nScratch directory/m)[1]).filter(name => name.endsWith('.spec.ts')), [named]);
  const reconcilerPrompt = events.find(event => event.kind === 'agent-start' && event.id === 'reconciler').prompt;
  assert.ok(reconcilerPrompt.includes(unknown));
  const changedNamed = out.report.changedFiles.find(file => file.path === named);
  assert.equal(changedNamed.preexisting, true);
  assert.equal(await readFile(changedNamed.backupPath, 'utf8'), 'preexisting named edit\n');
  assert.equal(await readFile(path.join(f.repoDir, unknown), 'utf8'), 'repaired unknown suite\n');
  assert.deepEqual(out.report.guard.violations, []);
});

test('full sweep excludes unavailable editions before starting agents and records the omission', async t => {
  const f = await fullSweepFixture(t, { count: 2 });
  const original = f.services.loadInventory;
  f.services.loadInventory = async () => (await original()).map((area, index) => ({
    ...area, editions: index === 0 ? ['core'] : ['pocock', 'core'],
  }));
  f.services.environment = { ...f.services.environment, TICKETRY_EDITION: 'pocock' };
  const out = await runSweep(['--concurrency', '1'], f);
  assert.equal(out.exitCode, 0, JSON.stringify(out.report));
  assert.equal(out.report.edition, 'pocock');
  assert.deepEqual(out.report.areas.map(area => area.id), ['area-1']);
  assert.equal(out.report.skippedByEdition[0].id, 'area-0');
  const starts = (await f.events()).filter(event => event.kind === 'agent-start');
  assert.ok(!starts.some(event => event.id === 'area-0'));
  assert.match(starts.find(event => event.id === 'area-1').prompt, /TICKETRY_EDITION='pocock'/);
});

test('desktop-only browser exclusions retain a desktop lease and require no browser stack or suite', async t => {
  const f = await fullSweepFixture(t, { count: 1, desktop: true });
  const original = f.services.loadInventory;
  f.services.loadInventory = async () => (await original()).map(area => ({
    ...area, surfaces: ['desktop', 'manual'], exclusion: 'desktop-only',
    suite: { exclusion: 'desktop-only', reason: 'Native shortcut routing' },
  }));
  f.services.createWebStackPool = () => { throw new Error('A desktop-only area must not start a browser stack'); };
  const { readFile, writeFile } = await import('node:fs/promises');
  const codex = new URL('file://' + f.repoDir + '/bin/codex');
  await writeFile(codex, (await readFile(codex, 'utf8')).replace('"outcome":"passed"', '"outcome":"not-run"'));
  const out = await runSweep(['--concurrency', '1'], f);
  assert.equal(out.exitCode, 0, JSON.stringify(out.report));
  assert.equal(out.report.areas[0].manual, false);
  assert.equal(out.report.areas[0].desktop.status, 'ready');
  assert.equal(out.report.verification.length, 0);
  const events = await f.events();
  assert.equal(events.filter(event => event.kind === 'desktop-acquire').length, 1);
  assert.equal(events.filter(event => event.kind === 'web-acquire').length, 0);
  assert.match(events.find(event => event.kind === 'agent-start' && event.id === 'area-0').prompt, /No runnable browser suite/);
});
