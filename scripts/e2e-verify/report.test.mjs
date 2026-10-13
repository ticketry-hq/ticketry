import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import { determineExitCode, writeReport } from './report.mjs';

const unchanged = { status: 'unchanged', filesChanged: [], subFeatures: { added: [], updated: [], removed: [] }, casesChanged: { added: [], updated: [] }, suiteRun: { command: 'fixture', outcome: 'passed' }, suspectedDefects: [], unreachablePaths: [], crossAreaFindings: [], requestedSharedFileChanges: [] };

const clean = () => ({ scope: { kind: 'full', areas: ['settings'] }, model: 'test-model', concurrency: 3, durationMs: 1000,
  areas: [{ id: 'settings', status: 'unchanged', result: structuredClone(unchanged) }],
  baseline: { status: 'checked', mapViolations: ['old violation'], counterpartGaps: [] }, after: { status: 'checked', mapViolations: [], counterpartGaps: [] },
  verification: [{ areaId: 'settings', status: 'passed', counts: { passed: 2 }, artifacts: ['/tmp/evidence.png'] }],
  changedFiles: [{ path: 'docs/feature-map/settings.md', preexisting: true, backupPath: '/tmp/backup.md' }],
  guard: { fatal: [], violations: [] }, manualAreas: [], unverifiedDesktop: [],
  reconciliation: {status:'complete',unresolved:{mapViolations:[],counterpartGaps:[],findings:[]}},
  fullVerification: { suite: { status:'verified', exitCode:0, complete:true, filtered:false, counts:{passed:2}, cases:[{status:'verified'}] }, studioTest:{status:'passed',exitCode:0} },
});
test('exit policy distinguishes clean full work, unresolved evidence and aborted checkout', () => {
  assert.equal(determineExitCode(clean()), 0);
  assert.equal(determineExitCode({ ...clean(), unverifiedDesktop: ['settings'] }), 1);
  assert.equal(determineExitCode({ ...clean(), areas: [{ id: 'settings', status: 'incomplete', reason: 'timeout' }] }), 1);
  assert.equal(determineExitCode({ ...clean(), after: { status: 'checked', mapViolations: [], counterpartGaps: ['missing suite'] } }), 1);
  assert.equal(determineExitCode({ ...clean(), guard: { fatal: [], violations: ['out-of-set write'] } }), 2);
  assert.equal(determineExitCode({ ...clean(), abortReason: 'preflight failed' }), 2);
});

test('report persists honest scope, preexisting backups, evidence and contract changes without removing earlier artifacts', async () => {
  const runDir = await mkdtemp(path.join(os.tmpdir(), 'sweep-report-'));
  try {
    const report = { ...clean(), scope:{kind:'filtered',areas:['settings']}, inventory:{orphanSuites:[{path:'studio/e2e/features/orphan.spec.ts',areaId:null}]}, exitCode: 1 };
    const paths = await writeReport({ runDir, report });
    assert.deepEqual(JSON.parse(await readFile(paths.jsonPath, 'utf8')), report);
    const markdown = await readFile(paths.markdownPath, 'utf8');
    for (const text of ['Filtered run did not run the full suite', 'test-model', 'pre-existing', '/tmp/backup.md', 'old violation', 'Counterpart gaps', 'settings', '[/tmp/evidence.png](/tmp/evidence.png)', 'passed','studio/e2e/features/orphan.spec.ts']) assert.ok(markdown.includes(text), text);
  } finally { await rm(runDir, { recursive: true, force: true }); }
});


test('verified labels cannot conceal failing, skipped, flaky or unrun verification evidence', () => {
  for (const counts of [{passed:1,failed:1}, {passed:1,skipped:1}, {pass:1,skip:1}, {passed:1,flaky:1}, {passed:1,unrun:1}, {passed:0}]) {
    assert.equal(determineExitCode({...clean(), verification:[{areaId:'settings',status:'verified',exitCode:0,counts}]}), 1, JSON.stringify(counts));
  }
  assert.equal(determineExitCode({...clean(), verification:[{status:'verified',counts:{passed:1},cases:[{status:'unrun'}]}]}),1);
  assert.equal(determineExitCode({...clean(), verification:[{status:'verified',counts:{passed:1},sourceChanged:true}]}),1);
});

test('clean exit requires completed schema-valid area evidence and no unresolved shared requests', () => {
  for (const result of [undefined, {}, {...unchanged,status:'incomplete'}]) assert.equal(determineExitCode({...clean(),areas:[{id:'settings',status:'unchanged',result}]}),1);
  assert.equal(determineExitCode({...clean(),areas:[]}),1);
  assert.equal(determineExitCode({...clean(),reconciliation:{status:'incomplete'},areas:[{id:'settings',status:'updated',result:{...unchanged,requestedSharedFileChanges:[{path:'docs/feature-map/README.md',reason:'index entry'}]}}]}),1);
});


test('updated runnable areas need authoritative verification; manual comparisons remain manual by design', () => {
  const area={...clean().areas[0],status:'updated',result:{...unchanged,status:'updated'}};
  assert.equal(determineExitCode({...clean(),areas:[area],verification:[]}),1);
  const manual={...area,manual:true,result:{...area.result,suiteRun:{command:'',outcome:'not-run'}}};
  assert.equal(determineExitCode({...clean(),areas:[manual],verification:[],manualAreas:['settings']}),0);
});


test('unchecked contracts cannot produce a clean exit or clean findings in abort reports', async () => {
  const unchecked={status:'not-run',mapViolations:[],counterpartGaps:[]};
  assert.equal(determineExitCode({...clean(),after:unchecked}),1);
  assert.equal(determineExitCode({...clean(),baseline:undefined}),1);
  const runDir=await mkdtemp(path.join(os.tmpdir(),'unchecked-report-'));
  try {
    const paths=await writeReport({runDir,report:{...clean(),abortReason:'Login failed',baseline:unchecked,after:unchecked,exitCode:2}});
    const markdown=await readFile(paths.markdownPath,'utf8');
    assert.match(markdown,/Before: map violations\n\nUnchecked/);
    assert.match(markdown,/After: Counterpart gaps\n\nUnchecked/);
    assert.doesNotMatch(markdown,/Before: map violations\n\nNone/);
  } finally {await rm(runDir,{recursive:true,force:true});}
});


test('full-run exit table requires both independent gates and never marks filtered sweeps complete', () => {
  assert.equal(determineExitCode({...clean(),scope:{kind:'filtered'}}),1);
  assert.equal(determineExitCode({...clean(),reconciliation:undefined}),1);
  for (const fullVerification of [undefined,{}, {suite:clean().fullVerification.suite}, {studioTest:clean().fullVerification.studioTest},
    {...clean().fullVerification,studioTest:{status:'passed',exitCode:1}},
    {...clean().fullVerification,studioTest:{status:'passed',exitCode:0,timedOut:true}},
    {...clean().fullVerification,suite:{...clean().fullVerification.suite,exitCode:undefined}},
    {...clean().fullVerification,suite:{...clean().fullVerification.suite,complete:false}},
    {...clean().fullVerification,suite:{...clean().fullVerification.suite,filtered:true}},
    {...clean().fullVerification,suite:{...clean().fullVerification.suite,sourceChanged:true}},
    {...clean().fullVerification,suite:{...clean().fullVerification.suite,cases:[{status:'unrun'}]}}]) {
    assert.equal(determineExitCode({...clean(),fullVerification}),1,JSON.stringify(fullVerification));
  }
});

test('reconciliation clears only resolved shared findings while preserving area defect evidence', () => {
  const shared={...unchanged,crossAreaFindings:[{area:'other',description:'shared fixture',evidence:'studio/e2e/other.spec.ts'}],requestedSharedFileChanges:[{path:'docs/feature-map/README.md',reason:'index'}]};
  const report={...clean(),areas:[{id:'settings',status:'unchanged',result:shared}],reconciliation:{status:'complete',unresolved:{mapViolations:[],counterpartGaps:[],findings:[]}}};
  assert.equal(determineExitCode(report),0);
  assert.equal(determineExitCode({...report,reconciliation:{...report.reconciliation,unresolved:{findings:['remaining']}}}),1);
  assert.equal(determineExitCode({...report,areas:[{...report.areas[0],result:{...shared,suspectedDefects:[{description:'defect',evidence:'fixture'}]}}]}),1);
});
