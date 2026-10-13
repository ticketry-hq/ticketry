import assert from 'node:assert/strict';
import test from 'node:test';
import { mkdtemp, mkdir, writeFile, readFile, rm, access } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { createWebStackPool } from './web-stack-pool.mjs';

async function fixture(t, inherited = {}) {
  const root = await mkdtemp(path.join(tmpdir(), 'stack-pool-test-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  await mkdir(path.join(root, 'bin'));
  const tmux = path.join(root, 'bin/tmux');
  const marker = path.join(root, 'tmux.jsonl');
  await writeFile(tmux, `#!/usr/bin/env node\nrequire('node:fs').appendFileSync(${JSON.stringify(marker)},JSON.stringify(process.argv.slice(2))+'\\n');`, {mode: 0o755});
  const server = path.join(root, 'server.mjs');
  await writeFile(server, `import http from 'node:http'; import {writeFileSync} from 'node:fs';
writeFileSync(process.env.MUXED_DATA_DIR+'/environment.json', JSON.stringify(process.env));
const server=http.createServer((req,res)=>res.end('Ticketry fixture'));
server.listen(Number(process.env.MUXED_FRONTEND_PORT), '127.0.0.1');`);
  const pool = createWebStackPool({repoDir:root, temporaryRoot:root,
    environment:{...process.env, ...inherited, TICKETRY_DESKTOP_ACCEPTANCE_TMUX:tmux, PATH:path.join(root,'bin')+path.delimiter+process.env.PATH},
    stackCommand:[process.execPath, server], warmUpCommands:[], onboard:async()=>{}, startupTimeoutMs:5000});
  t.after(()=>pool.close());
  return {root,pool,marker};
}

test('a released web stack removes its isolated profile and stops its private tmux server', async(t)=>{
  const {pool,marker} = await fixture(t);
  const stack = await pool.acquire();
  assert.equal((await fetch(stack.url)).status,200);
  const env = JSON.parse(await readFile(path.join(stack.dataDir,'environment.json'),'utf8'));
  assert.equal(env.MUXED_FORCE_SQLITE,'true');
  assert.ok(![5174,4173,18787].includes(stack.frontendPort));
  const approved = JSON.parse(await readFile(path.join(stack.dataDir,'approved-executables.json'),'utf8'));
  assert.ok(approved.tools.find(row=>row.tool==='codex').path.startsWith(stack.temporaryDir));
  await stack.release();
  await assert.rejects(access(stack.dataDir));
  assert.deepEqual(JSON.parse((await readFile(marker,'utf8')).trim()),['-L',env.MUXED_TMUX_SOCKET,'kill-server']);
  await assert.rejects(fetch(stack.url));
});

test('startup timeout removes the profile and stops tmux even when the stack never serves HTTP', async(t)=>{
  const {root,pool,marker} = await fixture(t);
  await writeFile(path.join(root,'server.mjs'),`import {writeFileSync} from 'node:fs';
writeFileSync(${JSON.stringify(path.join(root,'profile'))},process.env.MUXED_DATA_DIR); setInterval(()=>{},1000);`);
  const started=Date.now();
  await assert.rejects(pool.acquire(),/timed out/);
  assert.ok(Date.now()-started<7000);
  const dataDir=await readFile(path.join(root,'profile'),'utf8');
  await assert.rejects(access(dataDir));
  assert.equal(JSON.parse((await readFile(marker,'utf8')).trim()).at(-1),'kill-server');
});

for (const signal of ['SIGINT','SIGTERM']) test(`${signal} removes live stack data and stops private tmux`, async(t)=>{
  const {root,pool,marker}=await fixture(t);
  await pool.close();
  const {spawn}=await import('node:child_process');
  const {once}=await import('node:events');
  const moduleUrl=new URL('./web-stack-pool.mjs',import.meta.url).href;
  const harness=path.join(root,'harness.mjs');
  await writeFile(harness,`import {createWebStackPool} from ${JSON.stringify(moduleUrl)};
const pool=createWebStackPool({repoDir:${JSON.stringify(root)},temporaryRoot:${JSON.stringify(root)},environment:{...process.env,TICKETRY_DESKTOP_ACCEPTANCE_TMUX:${JSON.stringify(path.join(root,'bin/tmux'))}},stackCommand:[process.execPath,${JSON.stringify(path.join(root,'server.mjs'))}],warmUpCommands:[],onboard:async()=>{}});
const stack=await pool.acquire();console.log(JSON.stringify(stack));`);
  const child=spawn(process.execPath,[harness],{stdio:['ignore','pipe','pipe']});
  t.after(()=>child.kill('SIGKILL'));
  const text=await new Promise((resolve,reject)=>{child.stdout.once('data',chunk=>resolve(chunk.toString()));child.once('error',reject);});
  const stack=JSON.parse(text);
  const exit=once(child,'exit');
  child.kill(signal);
  await exit;
  await assert.rejects(access(stack.dataDir));
  assert.equal(JSON.parse((await readFile(marker,'utf8')).trim()).at(-1),'kill-server');
  await assert.rejects(fetch(stack.url));
});

test('warm-up builds once for multiple callers',async(t)=>{
  const {root,pool}=await fixture(t); await pool.close();
  const marker=path.join(root,'builds');
  const build=path.join(root,'build.mjs');
  await writeFile(build,`import {appendFileSync} from 'node:fs';appendFileSync(${JSON.stringify(marker)},'built\\n');`);
  const warmed=createWebStackPool({repoDir:root,warmUpCommands:[[process.execPath,build]]});
  t.after(()=>warmed.close());
  await Promise.all([warmed.warmUp(),warmed.warmUp()]); await warmed.warmUp();
  assert.equal(await readFile(marker,'utf8'),'built\n');
});

test('SIGTERM during adapter warm-up stops the build process tree',async(t)=>{
  const {root,pool}=await fixture(t);await pool.close();
  const {spawn}=await import('node:child_process');const {once}=await import('node:events');
  const build=path.join(root,'build.mjs');
  await writeFile(build,`import {spawn} from 'node:child_process';
const grandchild=spawn(process.execPath,['-e',"process.on('SIGTERM',()=>{});console.log('ready');setInterval(()=>{},1000)"],{stdio:['ignore','pipe','ignore']});
grandchild.stdout.once('data',()=>console.log(JSON.stringify({pid:process.pid,grandchild:grandchild.pid})));setInterval(()=>{},1000);`);
  const harness=path.join(root,'warmup-harness.mjs');
  await writeFile(harness,`import {createWebStackPool} from ${JSON.stringify(new URL('./web-stack-pool.mjs',import.meta.url).href)};
const pool=createWebStackPool({repoDir:${JSON.stringify(root)},warmUpCommands:[[process.execPath,${JSON.stringify(build)}]]});
try {await pool.warmUp();} catch {} `);
  const child=spawn(process.execPath,[harness],{stdio:['ignore','pipe','pipe']});t.after(()=>child.kill('SIGKILL'));
  const pids=JSON.parse(await new Promise(resolve=>child.stdout.once('data',chunk=>resolve(chunk.toString()))));
  const exit=once(child,'exit');child.kill('SIGTERM');await exit;
  for(const pid of [pids.pid,pids.grandchild]) assert.throws(()=>process.kill(pid,0),{code:'ESRCH'});
});

test('lease timeout tears down the serving stack and private tmux',async(t)=>{
  const {root,pool,marker}=await fixture(t);await pool.close();
  const timed=createWebStackPool({repoDir:root,temporaryRoot:root,environment:{...process.env,TICKETRY_DESKTOP_ACCEPTANCE_TMUX:path.join(root,'bin/tmux')},stackCommand:[process.execPath,path.join(root,'server.mjs')],warmUpCommands:[],onboard:async()=>{},lifetimeMs:1000});
  t.after(()=>timed.close());
  const stack=await timed.acquire();
  await new Promise(resolve=>setTimeout(resolve,1500));
  await stack.release();
  await assert.rejects(access(stack.dataDir));
  assert.equal(JSON.parse((await readFile(marker,'utf8')).trim()).at(-1),'kill-server');
});

test('timeout while onboarding stops the browser driver before profile removal',async(t)=>{
  const {root,pool,marker}=await fixture(t);await pool.close();
  await mkdir(path.join(root,'studio'));
  const cliDir=path.join(root,'node_modules/@playwright/test');await mkdir(cliDir,{recursive:true});
  await writeFile(path.join(cliDir,'package.json'),JSON.stringify({exports:{'./cli':'./cli.js'}}));
  const driverMarker=path.join(root,'driver.json');
  await writeFile(path.join(cliDir,'cli.js'),`const {spawn}=require('node:child_process');
const child=spawn(process.execPath,['-e',"process.on('SIGTERM',()=>{});console.log('ready');setInterval(()=>{},1000)"],{detached:true,stdio:['ignore','pipe','ignore']});
child.stdout.once('data',()=>require('node:fs').writeFileSync(${JSON.stringify(driverMarker)},JSON.stringify({parent:process.pid,child:child.pid})));
setInterval(()=>{},1000);`);
  const timed=createWebStackPool({repoDir:root,temporaryRoot:root,environment:{...process.env,TICKETRY_DESKTOP_ACCEPTANCE_TMUX:path.join(root,'bin/tmux')},stackCommand:[process.execPath,path.join(root,'server.mjs')],warmUpCommands:[],lifetimeMs:1500});
  t.after(()=>timed.close());
  await assert.rejects(timed.acquire(),/lease released/);
  const pids=JSON.parse(await readFile(driverMarker,'utf8'));
  t.after(()=>{for(const pid of [pids.parent,pids.child]) {try {process.kill(pid,'SIGKILL');} catch {}}});
  for(const pid of [pids.parent,pids.child]) assert.throws(()=>process.kill(pid,0),{code:'ESRCH'});
  assert.equal(JSON.parse((await readFile(marker,'utf8')).trim()).at(-1),'kill-server');
});

test('inherited live product-directory aliases are rebound to the disposable profile',async(t)=>{
  const {pool}=await fixture(t,{TICKETRY_DATA_DIR:'/private/tmp/live-data-do-not-open',TICKETRY_PRODUCT_DATA_DIR:'/private/tmp/live-product-do-not-open',MUXED_DATA_DIR:'/private/tmp/live-legacy-do-not-open',MUXED_DEVELOPMENT_LOG_PATH:'/private/tmp/live-log-do-not-touch'});
  const stack=await pool.acquire();
  const env=JSON.parse(await readFile(path.join(stack.dataDir,'environment.json'),'utf8'));
  assert.equal(env.TICKETRY_DATA_DIR,stack.dataDir);
  assert.equal(env.TICKETRY_PRODUCT_DATA_DIR,stack.dataDir);
  assert.equal(env.MUXED_DATA_DIR,stack.dataDir);
  assert.equal(env.MUXED_DEVELOPMENT_LOG_PATH,path.join(stack.temporaryDir,'development.log'));
});

test('shared web defaults cannot redirect a disposable stack to a live tmux server',async(t)=>{
  const {root,pool,marker}=await fixture(t);
  await mkdir(path.join(root,'.ticketry-dev'));
  await writeFile(path.join(root,'.ticketry-dev/web-defaults.json'),JSON.stringify({overrideEnvironment:true,environment:{MUXED_TMUX_SOCKET:'live-muxed'}}));
  await assert.rejects(pool.acquire(),/override disposable stack isolation/);
  assert.notEqual(JSON.parse((await readFile(marker,'utf8')).trim())[1],'live-muxed');
});

test('stack preserves build PATH while the approved absolute Codex executable remains a fixture',async(t)=>{
  const {root,pool}=await fixture(t);
  await mkdir(path.join(root,'studio/scripts'),{recursive:true});
  await writeFile(path.join(root,'studio/scripts/desktop-acceptance-provider.mjs'),"console.log('codex-cli 0.0.0-ticketry-acceptance');\n");
  const stack=await pool.acquire();
  const env=JSON.parse(await readFile(path.join(stack.dataDir,'environment.json'),'utf8'));
  assert.equal(env.PATH,path.join(root,'bin')+path.delimiter+process.env.PATH);
  const approved=JSON.parse(await readFile(path.join(stack.dataDir,'approved-executables.json'),'utf8'));
  const executable=approved.tools.find(row=>row.tool==='codex').path;
  assert.ok(path.isAbsolute(executable));
  const {spawnSync}=await import('node:child_process');
  const version=spawnSync(executable,['--version'],{env,encoding:'utf8'});
  assert.equal(version.status,0);
  assert.equal(version.stdout.trim(),'codex-cli 0.0.0-ticketry-acceptance');
});

test('shared defaults cannot change the compiled edition of a disposable stack', async t => {
  const { root, pool } = await fixture(t, { TICKETRY_EDITION: 'core' });
  await mkdir(path.join(root, '.ticketry-dev'));
  await writeFile(path.join(root, '.ticketry-dev/web-defaults.json'), JSON.stringify({
    overrideEnvironment: true, environment: { TICKETRY_EDITION: 'pocock' },
  }));
  await assert.rejects(pool.acquire(), /override disposable stack isolation/);
});

test('shared cancellation interrupts stack startup and awaits disposable cleanup', async t => {
  const {root,pool}=await fixture(t);await pool.close();
  await writeFile(path.join(root,'server.mjs'), `import {writeFileSync} from 'node:fs';writeFileSync(${JSON.stringify(path.join(root,'started'))},process.env.MUXED_DATA_DIR);setInterval(()=>{},1000);`);
  const controller=new AbortController();
  const owned=createWebStackPool({repoDir:root,temporaryRoot:root,signal:controller.signal,environment:{...process.env,TICKETRY_DESKTOP_ACCEPTANCE_TMUX:path.join(root,'bin/tmux')},stackCommand:[process.execPath,path.join(root,'server.mjs')],warmUpCommands:[],startupTimeoutMs:5000});
  t.after(()=>owned.close());
  const acquire=owned.acquire(); const rejected=assert.rejects(acquire,/sweep cancelled/);
  const {setTimeout:delay}=await import('node:timers/promises');
  let dataDir;while(!dataDir){try{dataDir=await readFile(path.join(root,'started'),'utf8');}catch{await delay(10);}}
  controller.abort(new Error('sweep cancelled'));
  await rejected;await owned.close();
  await assert.rejects(access(dataDir));
});
