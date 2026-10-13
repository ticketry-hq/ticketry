import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { verifyArea } from './verification.mjs';

test('suite verification executes I5 with private ports and refuses missing evidence', async () => {
 const root = mkdtempSync(join(tmpdir(), 'verify-suite-'));
 const oldPath = process.env.PATH;
 const oldBrowserEndpoint = process.env.PW_TEST_CONNECT_WS_ENDPOINT;
 process.env.PW_TEST_CONNECT_WS_ENDPOINT = 'ws://127.0.0.1:49999/inherited-stale';
 try {
  const put = (path, source) => { const file = join(root, path); mkdirSync(join(file, '..'), {recursive:true}); writeFileSync(file, source); };
  put('studio/src/test/feature-map/featureSuites.mjs', `export const deriveFeatureRegistry=()=>({features:[{id:'area',suite:{path:'suite'},cases:[]}]});`);
  put('studio/scripts/feature-e2e/selection.mjs', `export const selectFeatures=()=>({features:[{id:'area'}],cases:[{id:'case'}]}); export const planInvocations=()=>[{id:'area',file:'suite',caseIds:['case']}];`);
  put('studio/scripts/run-feature-e2e.mjs', `export const buildPlaywrightCommand=()=>['bun','suite'];`);
  put('studio/scripts/feature-e2e/provenance.mjs', `export const sourceHashes=()=>({});`);
  put('studio/scripts/playwright-profile.mjs', `export const createPlaywrightProfile=()=>({dataDirectory:'/private/fixture',providerDirectory:'/private/fixture/provider'}); export const cleanupPlaywrightProfile=()=>({clean:true});`);
  put('studio/scripts/feature-e2e/results.mjs', `export const analyzeFeatureResults=({reports})=>({successful:!!reports.area,totals:{tests:reports.area?1:0},cases:[{id:'case',status:'unrun'},{id:'unselected',status:'unrun'}],problems:reports.area?[]:['missing report']});`);
  put('bin/bun', '#!/bin/sh\n[ "$TICKETRY_E2E_FRONTEND_PORT" = 41001 ] || exit 9\n[ "$TICKETRY_E2E_ADAPTER_PORT" = 41002 ] || exit 9\n[ -z "$TICKETRY_E2E_EXTERNAL_SERVER" ] || exit 9\n[ "$PW_TEST_CONNECT_WS_ENDPOINT" = "$EXPECTED_BROWSER_ENDPOINT" ] || exit 9\nexit 0\n');
  const {chmodSync}=await import('node:fs'); chmodSync(join(root,'bin/bun'),0o755);
  process.env.PATH = `${join(root,'bin')}:${oldPath}`;
  const result = await verifyArea({repoDir:root,area:{id:'area'},env:{TICKETRY_E2E_FRONTEND_PORT:'41001',TICKETRY_E2E_ADAPTER_PORT:'41002',TICKETRY_E2E_EXTERNAL_SERVER:'1'},artifactDir:join(root,'artifacts')});
  assert.equal(result.status,'failed'); assert.equal(result.exitCode,1); assert.deepEqual(result.problems,['missing report']); assert.equal(result.filtered,true);
  assert.equal(result.invocations[0].exitCode, 0);
  assert.deepEqual(result.cases, [{id:'case',status:'unrun'}]);
  const endpoint = 'ws://127.0.0.1:40123/owned';
  const connected = await verifyArea({repoDir:root,area:{id:'area'},env:{TICKETRY_E2E_FRONTEND_PORT:'41001',TICKETRY_E2E_ADAPTER_PORT:'41002',PW_TEST_CONNECT_WS_ENDPOINT:endpoint,EXPECTED_BROWSER_ENDPOINT:endpoint},artifactDir:join(root,'connected-artifacts')});
  assert.equal(connected.invocations[0].exitCode, 0);
  for (const port of ['5174', '4173', '18787']) {
    await assert.rejects(verifyArea({repoDir:root,area:{id:'area'},env:{TICKETRY_E2E_FRONTEND_PORT:port,TICKETRY_E2E_ADAPTER_PORT:'41002'},artifactDir:join(root,'bad')}), /private ports/);
  }
 } finally {process.env.PATH=oldPath; if (oldBrowserEndpoint === undefined) delete process.env.PW_TEST_CONNECT_WS_ENDPOINT; else process.env.PW_TEST_CONNECT_WS_ENDPOINT = oldBrowserEndpoint;rmSync(root,{recursive:true,force:true});}
});

test('full verification selects all I5 suites and verifies studio tests with independent artifacts', async () => {
 const root = mkdtempSync(join(tmpdir(), 'verify-full-'));
 try {
  const put = (path, source) => { const file = join(root, path); mkdirSync(join(file, '..'), {recursive:true}); writeFileSync(file, source); };
  put('studio/src/test/feature-map/featureSuites.mjs', `export const deriveFeatureRegistry=()=>({features:[{id:'area',suite:{path:'suite'},cases:[]}]});`);
  put('studio/scripts/feature-e2e/selection.mjs', `export const selectFeatures=(_,args)=>{if(args.length)throw Error('full selection must have no filters');return {features:[{id:'area'}],cases:[{id:'case'}],complete:true,filtered:false}};export const planInvocations=()=>[{id:'area',file:'suite',caseIds:['case']}];`);
  put('studio/scripts/run-feature-e2e.mjs', `export const buildPlaywrightCommand=()=>['bun','suite'];`);
  put('studio/scripts/feature-e2e/provenance.mjs', `import {existsSync} from 'node:fs';export const sourceHashes=()=>({changed:existsSync(new URL('../../../source-changed',import.meta.url))});`);
  put('studio/scripts/playwright-profile.mjs', `export const createPlaywrightProfile=()=>({dataDirectory:'/fixture',providerDirectory:'/fixture/providers'});export const cleanupPlaywrightProfile=()=>({clean:true});`);
  put('studio/scripts/feature-e2e/results.mjs', `export const analyzeFeatureResults=({manifest,reports})=>{if(!manifest.selection.complete)throw Error('incomplete manifest');return {successful:!!reports.area,verified:!!reports.area,totals:{passed:1},cases:[{id:'case',status:'verified'}],problems:reports.area?[]:['missing report']}};`);
  put('bin/bun', '#!/bin/sh\nif [ "$1" = suite ]; then echo "{}" > "$TICKETRY_E2E_ARTIFACT_DIR/results.json"; [ "$MUTATE_SOURCE" != 1 ] || touch source-changed; exit 0; fi\n[ "$1 $2 $3 $4" = "run --cwd studio test" ] || exit 8\nexit "${STUDIO_TEST_EXIT:-0}"\n');
  const {chmodSync}=await import('node:fs'); chmodSync(join(root,'bin/bun'),0o755);
  const api = await import('./verification.mjs');
  const env={PATH:`${join(root,'bin')}:${process.env.PATH}`,TICKETRY_E2E_FRONTEND_PORT:'41001',TICKETRY_E2E_ADAPTER_PORT:'41002'};
  const suite=await api.verifyFullSuite({repoDir:root,env,artifactDir:join(root,'artifacts/suite')});
  assert.equal(suite.status,'verified'); assert.equal(suite.filtered,false); assert.equal(suite.complete,true);
  assert.deepEqual(suite.cases,[{id:'case',status:'verified'}]);
  const changed=await api.verifyFullSuite({repoDir:root,env:{...env,MUTATE_SOURCE:'1'},artifactDir:join(root,'artifacts/changed')});
  assert.equal(changed.sourceChanged,true); assert.equal(changed.status,'failed'); assert.equal(changed.exitCode,1);
  const studio=await api.verifyStudioTests({repoDir:root,env,artifactDir:join(root,'artifacts/studio')});
  assert.equal(studio.status,'passed'); assert.equal(studio.exitCode,0); assert.deepEqual(studio.command,['bun','run','--cwd','studio','test']);
  const failing=await api.verifyStudioTests({repoDir:root,env:{...env,STUDIO_TEST_EXIT:'1'},artifactDir:join(root,'artifacts/failing')});
  assert.equal(failing.status,'failed'); assert.equal(failing.exitCode,1);
 } finally {rmSync(root,{recursive:true,force:true});}
});

test('Studio verification cancellation stops the active process tree before returning', async () => {
 const { existsSync, chmodSync, readFileSync } = await import('node:fs');
 const { setTimeout: delay } = await import('node:timers/promises');
 const { verifyStudioTests } = await import('./verification.mjs');
 const root = mkdtempSync(join(tmpdir(), 'verify-cancel-'));
 const controller = new AbortController();
 try {
  mkdirSync(join(root, 'bin'));
  const marker = join(root, 'ready'), later = join(root, 'later');
  const grandchild = `require('node:fs').writeFileSync(${JSON.stringify(marker)},String(process.pid));setTimeout(()=>require('node:fs').writeFileSync(${JSON.stringify(later)},'bad'),500);setInterval(()=>{},1000)`;
  writeFileSync(join(root,'bin/bun'), `#!${process.execPath}\nrequire('node:child_process').spawn(process.execPath,['-e',${JSON.stringify(grandchild)}],{detached:true,stdio:'ignore'});setInterval(()=>{},1000)`);
  chmodSync(join(root,'bin/bun'),0o755);
  const pending = verifyStudioTests({repoDir:root,env:{PATH:`${join(root,'bin')}:${process.env.PATH}`},artifactDir:join(root,'artifacts'),signal:controller.signal,timeoutMs:3000});
  while (!existsSync(marker)) await delay(10);
  controller.abort(new Error('user interrupted'));
  const result = await pending;
  assert.equal(result.status,'interrupted'); assert.equal(result.cancelled,true);
  await delay(550); assert.equal(existsSync(later),false);
  const { spawnSync } = await import('node:child_process');
  const state = spawnSync('ps',['-o','stat=','-p',readFileSync(marker,'utf8')],{encoding:'utf8'});
  assert.ok(state.status === 1 || state.stdout.trim().startsWith('Z'));
 } finally {controller.abort();rmSync(root,{recursive:true,force:true});}
});

test('full suite cancellation stops its active invocation and never starts the next suite', async () => {
 const {existsSync,chmodSync}=await import('node:fs');const {setTimeout:delay}=await import('node:timers/promises');
 const {verifyFullSuite}=await import('./verification.mjs');
 const root=mkdtempSync(join(tmpdir(),'verify-suite-cancel-'));const controller=new AbortController();
 try {
  const put=(path,source)=>{const file=join(root,path);mkdirSync(join(file,'..'),{recursive:true});writeFileSync(file,source);};
  put('studio/src/test/feature-map/featureSuites.mjs',`export const deriveFeatureRegistry=()=>({features:[]});`);
  put('studio/scripts/feature-e2e/selection.mjs',`export const selectFeatures=()=>({features:[],cases:[],complete:true});export const planInvocations=()=>[{id:'first'},{id:'second'}];`);
  put('studio/scripts/run-feature-e2e.mjs',`export const buildPlaywrightCommand=plan=>['bun',plan.id];`);
  put('studio/scripts/feature-e2e/provenance.mjs',`export const sourceHashes=()=>({});`);
  put('studio/scripts/playwright-profile.mjs',`import {appendFileSync} from 'node:fs';export const createPlaywrightProfile=()=>({});export const cleanupPlaywrightProfile=()=>{appendFileSync(${JSON.stringify(join(root,'cleaned'))},'clean');return {clean:true};};`);
  put('studio/scripts/feature-e2e/results.mjs',`export const analyzeFeatureResults=({manifest})=>({successful:!manifest.interrupted,verified:!manifest.interrupted,totals:{},cases:[],problems:[]});`);
  put('bin/bun',`#!${process.execPath}\nrequire('node:fs').writeFileSync(process.argv[2],'ready');setTimeout(()=>require('node:fs').writeFileSync('late-write','bad'),500);setInterval(()=>{},1000);`);
  chmodSync(join(root,'bin/bun'),0o755);
  const pending=verifyFullSuite({repoDir:root,env:{PATH:`${join(root,'bin')}:${process.env.PATH}`,TICKETRY_E2E_FRONTEND_PORT:'41001',TICKETRY_E2E_ADAPTER_PORT:'41002'},artifactDir:join(root,'artifacts'),signal:controller.signal,timeoutMs:3000});
  while(!existsSync(join(root,'first')))await delay(10);
  controller.abort(new Error('sweep cancelled'));
  const result=await pending;
  assert.equal(result.status,'interrupted');assert.equal(result.complete,false);assert.equal(result.exitCode,1);assert.equal(result.invocations.length,1);assert.equal(result.invocations[0].cleanup.clean,true);
  await delay(550);assert.equal(existsSync(join(root,'second')),false);assert.equal(existsSync(join(root,'late-write')),false);assert.equal(existsSync(join(root,'cleaned')),true);
 }finally{controller.abort();rmSync(root,{recursive:true,force:true});}
});
