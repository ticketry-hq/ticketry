import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, writeFile, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { runReconciliation } from './reconciliation.mjs';

const clean = { mapViolations: [], counterpartGaps: [] };
async function fixture(t) {
  const repoDir = await mkdtemp(path.join(tmpdir(), 'reconciler-'));
  t.after(() => rm(repoDir, { recursive: true, force: true }));
  const bin = path.join(repoDir, 'bin'); await mkdir(bin);
  await writeFile(path.join(bin, 'codex'), `#!${process.execPath}
const fs = require('node:fs'); const args = process.argv.slice(2);
let prompt='';process.stdin.on('data',value=>prompt+=value);process.stdin.on('end',()=>{
fs.appendFileSync('prompts.jsonl',JSON.stringify(prompt)+'\\n');
fs.writeFileSync(args[args.indexOf('-o')+1],JSON.stringify({status:'updated',filesChanged:[],unresolved:[]}));
});`, { mode: 0o755 });
  return { repoDir, runDir: path.join(repoDir, 'run'), inventory: {areas:[{id:'settings',entryPath:'docs/feature-map/settings.md',suitePaths:['studio/e2e/features/settings.spec.ts']}]}, areaResults:[{id:'settings',result:{requestedSharedFileChanges:[{path:'docs/feature-map/README.md',reason:'index row'}],crossAreaFindings:[]}}], contracts:clean, environment:{PATH:`${bin}${path.delimiter}${process.env.PATH}`} };
}
const prompts = async repoDir => (await readFile(path.join(repoDir,'prompts.jsonl'),'utf8')).trim().split('\n').map(JSON.parse);

test('one reconciler gets all area evidence and checks authoritative contracts after execution', async t => {
  const options = await fixture(t); let checks=0, authorized=false;
  const result = await runReconciliation({...options,beforePass:async writeSet=>{assert.ok(writeSet.includes('docs/feature-map/README.md'));authorized=true;},checkContracts:async()=>{assert.ok(authorized);checks++;assert.equal((await prompts(options.repoDir)).length,1);return clean;}});
  assert.equal(checks,1); assert.equal(result.status,'complete'); assert.equal(result.passes.length,1);
  const [prompt] = await prompts(options.repoDir); assert.match(prompt,/index row/);assert.match(prompt,/settings/);assert.match(prompt,/counterpartGaps/);
});

test('remaining contracts receive two repair passes with current findings and finish clean', async t => {
  const options = await fixture(t); let checks=0;
  const findings = [{mapViolations:[{message:'first remaining map gap'}],counterpartGaps:[]},{mapViolations:[],counterpartGaps:[{message:'second remaining suite gap'}]},clean];
  const result = await runReconciliation({...options,checkContracts:async()=>findings[checks++]});
  assert.equal(result.status,'complete');assert.equal(result.passes.length,3);assert.equal(checks,3);
  const texts=await prompts(options.repoDir);assert.match(texts[1],/first remaining map gap/);assert.match(texts[2],/second remaining suite gap/);assert.doesNotMatch(texts[2],/first remaining map gap/);
});

test('two exhausted repairs report the remaining contracts as unresolved', async t => {
  const options=await fixture(t), remaining={mapViolations:[{message:'cannot map folder'}],counterpartGaps:[{message:'orphan still exists'}]};
  const result=await runReconciliation({...options,checkContracts:async()=>remaining});
  assert.equal(result.status,'incomplete');assert.equal(result.passes.length,3);assert.deepEqual(result.unresolved.mapViolations,remaining.mapViolations);assert.deepEqual(result.unresolved.counterpartGaps,remaining.counterpartGaps);
});

test('checkout rejection stops repairs after checking the stopped agent', async t => {
  const options=await fixture(t);let checks=0;
  const result=await runReconciliation({...options,afterPass:async()=>false,checkContracts:async()=>{checks++;return {mapViolations:[{message:'remaining'}],counterpartGaps:[]};}});
  assert.equal(result.status,'incomplete');assert.equal(result.passes.length,1);assert.equal(checks,1);
});

test('write planning authorizes cross-area entries and orphan suites without granting product writes', async t => {
  const options=await fixture(t);
  options.inventory.orphanSuites=[{path:'studio/e2e/features/orphan.spec.ts'}];
  options.areaResults[0].result.crossAreaFindings=[{area:'settings',description:'merge duplicate',evidence:'suite duplicated'}, {area:'studio/src/main.ts',description:'unauthorized',evidence:'product source'}];
  const result=await runReconciliation({...options,checkContracts:async()=>clean});
  assert.ok(result.writeSet.includes('docs/feature-map/settings.md'));assert.ok(result.writeSet.includes('studio/e2e/features/settings.spec.ts'));assert.ok(result.writeSet.includes('studio/e2e/features/orphan.spec.ts'));assert.ok(!result.writeSet.includes('studio/src/main.ts'));assert.ok(!result.writeSet.includes('package.json'));
});

test('failed Codex never becomes clean success even with zero contract gaps', async t => {
  const options=await fixture(t);
  await writeFile(path.join(options.repoDir,'bin','codex'),`#!${process.execPath}\nprocess.exit(7);`,{mode:0o755});
  const result=await runReconciliation({...options,checkContracts:async()=>clean});
  assert.equal(result.status,'incomplete');assert.equal(result.passes.length,1);assert.match(result.passes[0].reason,/code 7/);
});

test('unsupported cross-area targets cannot be declared resolved by Codex', async t => {
  const options=await fixture(t);options.areaResults[0].result.crossAreaFindings=[{area:'unknown-area',description:'unknown',evidence:'no map'}];
  const result=await runReconciliation({...options,checkContracts:async()=>clean});
  assert.equal(result.status,'incomplete');assert.match(result.unresolved.findings.join(' '),/unknown-area/);
});

test('explicit convention targets are authorized and reported for post-reconciliation verification', async t => {
  const options=await fixture(t);options.areaResults[0].result.crossAreaFindings=[{area:'docs/feature-map/new-area.md',description:'entry',evidence:'gap'},{area:'studio/e2e/features/new-area.spec.ts',description:'suite',evidence:'gap'}];
  const result=await runReconciliation({...options,preexisting:['docs/feature-map/new-area.md'],checkContracts:async()=>clean});
  assert.equal(result.status,'complete');assert.deepEqual(result.crossAreaTargets,['docs/feature-map/new-area.md','studio/e2e/features/new-area.spec.ts']);
  const [prompt]=await prompts(options.repoDir);assert.match(prompt,/Never delete preexisting paths/);assert.match(prompt,/Never alter Git HEAD/);assert.match(prompt,/Preexisting paths/);
});

test('cancellation prevents reconciliation agent passes and contract checks', async t => {
  const options=await fixture(t);const controller=new AbortController();let checks=0;
  controller.abort(new Error('sweep cancelled'));
  const result=await runReconciliation({...options,signal:controller.signal,checkContracts:async()=>{checks++;return clean;}});
  assert.equal(result.status,'incomplete');assert.equal(result.cancelled,true);assert.equal(result.passes.length,0);assert.equal(checks,0);
});

test('cancellation stops active reconciliation and skips repair passes', async t => {
  const options=await fixture(t);const controller=new AbortController();let checks=0;
  await writeFile(path.join(options.repoDir,'bin','codex'),`#!${process.execPath}\nrequire('node:fs').writeFileSync('started','ready');setTimeout(()=>require('node:fs').writeFileSync('late-write','bad'),500);setInterval(()=>{},1000);`,{mode:0o755});
  const pending=runReconciliation({...options,signal:controller.signal,options:{agentTimeoutMs:3000},checkContracts:async()=>{checks++;return {mapViolations:[{message:'gap'}],counterpartGaps:[]};}});
  const {setTimeout:delay}=await import('node:timers/promises');
  const {access}=await import('node:fs/promises');
  let started=false;while(!started){try{await access(path.join(options.repoDir,'started'));started=true;}catch{await delay(10);}}
  controller.abort(new Error('sweep cancelled'));
  const result=await pending;
  assert.equal(result.cancelled,true);assert.equal(result.status,'incomplete');assert.equal(result.passes.length,1);assert.equal(checks,0);
  await delay(550);await assert.rejects(access(path.join(options.repoDir,'late-write')));
});
