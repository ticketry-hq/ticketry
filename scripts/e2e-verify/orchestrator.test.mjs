import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, writeFile, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { runSweep } from './orchestrator.mjs';

const result = { status:'updated', filesChanged:[{path:'docs/feature-map/example.md',reason:'drift'}], subFeatures:{added:[],updated:['example'],removed:[]}, casesChanged:{added:[],updated:[]}, suiteRun:{command:'fixture',outcome:'passed'}, suspectedDefects:[], unreachablePaths:[], crossAreaFindings:[], requestedSharedFileChanges:[] };
async function fixture(t, behavior='edit', desktop=false) {
  const repoDir = await mkdtemp(path.join(tmpdir(),'sweep-test-'));
  t.after(()=>rm(repoDir,{recursive:true,force:true}));
  const git=(...args)=>execFileSync('git',args,{cwd:repoDir});
  await mkdir(path.join(repoDir,'docs/feature-map'),{recursive:true});
  await mkdir(path.join(repoDir,'bin'));
  await mkdir(path.join(repoDir,'product'));
  await writeFile(path.join(repoDir,'.gitignore'),'.ticketry-dev/\nbin/\n');
  await writeFile(path.join(repoDir,'docs/feature-map/example.md'),'original\n');
  await writeFile(path.join(repoDir,'product/code.txt'),'product\n');
  git('init');git('config','user.email','fixture@example.test');git('config','user.name','fixture');git('add','.');git('commit','-m','baseline');
  await writeFile(path.join(repoDir,'docs/feature-map/example.md'),'preexisting\n');
  const executable = `#!/usr/bin/env node\nconst fs=require('fs'); const cp=require('child_process'); const args=process.argv.slice(2); if(args[0]==='login') process.exit(0); let data='';process.stdin.on('data',s=>data+=s);process.stdin.on('end',()=>{const behavior=${JSON.stringify(behavior)};if(behavior==='timeout'){setTimeout(()=>{},60000);return;}fs.writeFileSync('docs/feature-map/example.md','updated\\n');if(behavior==='outside')fs.writeFileSync('product/code.txt','unauthorized');if(behavior==='commit'){cp.execFileSync('git',['add','.']);cp.execFileSync('git',['commit','-m','agent']);}fs.writeFileSync(args[args.indexOf('-o')+1],JSON.stringify(behavior==='invalid'?{}:${JSON.stringify(result)}));});\n`;
  await writeFile(path.join(repoDir,'bin/codex'),executable,{mode:0o755});
  const area={id:'example',entryPath:'docs/feature-map/example.md',suitePaths:[],surfaces:desktop?['browser','desktop']:['browser'],relevantCode:['product/'],selection:{specFiles:[],tags:[]},subFeatures:['example'],manual:false};
  let verified=false;
  const services={
    createBrowserBridge:async()=>({browserEndpoint:"ws://127.0.0.1:30003",release:async()=>{}}),
    preflight:async()=>({mapViolations:[],counterpartGaps:[]}),
    loadInventory:async()=>[area],
    checkContracts:async()=>({mapViolations:[],counterpartGaps:[]}),
    createWebStackPool:()=>({warmUp:async()=>{},acquire:async()=>({url:'http://127.0.0.1:30001',adapterUrl:'http://127.0.0.1:30002',temporaryDir:repoDir,release:async()=>{}}),close:async()=>{}}),
    createDesktopSlot:()=>({warmUp:async()=>({status:'unavailable',reason:'fixture desktop unavailable'}),acquire:async()=>({status:'unavailable',reason:'fixture desktop unavailable'}),close:async()=>{}}),
    verifyArea:async()=>{verified=true;return {status:'passed',counts:{pass:1,fail:0,skip:0,flaky:0},artifacts:[]};},
    environment:{...process.env,PATH:path.join(repoDir,'bin')+path.delimiter+process.env.PATH},
  };
  return {repoDir,services,get verified(){return verified;}};
}
test('well-behaved edits are reported with preexisting backup and authoritative verification',async t=>{
  const f=await fixture(t);const out=await runSweep(['--feature','example'],f);
  assert.equal(out.exitCode,1);assert.equal(f.verified,true);
  const file=out.report.changedFiles.find(f=>f.path==='docs/feature-map/example.md');
  assert.equal(file.preexisting,true);assert.equal(await readFile(file.backupPath,'utf8'),'preexisting\n');
  assert.match(await readFile(path.join(out.runDir,'report.md'),'utf8'),/did not run the full suite/i);
  assert.equal(JSON.parse(await readFile(path.join(out.runDir,'report.json'),'utf8')).exitCode,1);
});
test('out-of-set write aborts, reports attribution uncertainty, and preserves the write',async t=>{
  const f=await fixture(t,'outside');const out=await runSweep(['--feature','example'],f);
  assert.equal(out.exitCode,2);assert.equal(await readFile(path.join(f.repoDir,'product/code.txt'),'utf8'),'unauthorized');
  assert.equal(out.report.guard.violations[0].path,'product/code.txt');
  assert.match(out.report.guard.violations[0].message,/sweep or a concurrent edit/);
});
test('agent git commit aborts and never reverses the commit',async t=>{
  const f=await fixture(t,'commit');const out=await runSweep(['--feature','example'],f);
  assert.equal(out.exitCode,2);assert.ok(out.report.guard.fatal.some(v=>v.kind==='head'));
  assert.equal(execFileSync('git',['log','-1','--format=%s'],{cwd:f.repoDir,encoding:'utf8'}).trim(),'agent');
});
test('invalid result remains incomplete despite authoritative verification',async t=>{
  const f=await fixture(t,'invalid');const out=await runSweep(['--feature','example'],f);
  assert.equal(out.exitCode,1);assert.equal(out.report.areas[0].status,'incomplete');assert.match(out.report.areas[0].reason,/Invalid result/);
});
test('timeout reports incomplete and preserves earlier run reports',async t=>{
  const f=await fixture(t,'timeout');const earlier=path.join(f.repoDir,'.ticketry-dev/e2e-verify/earlier');await mkdir(earlier,{recursive:true});await writeFile(path.join(earlier,'report.md'),'keep');
  const out=await runSweep(['--feature','example','--agent-timeout','0.003'],f);
  assert.equal(out.exitCode,1);assert.equal(out.report.areas[0].status,'incomplete');assert.match(out.report.areas[0].reason,/timeout/);
  assert.equal(await readFile(path.join(earlier,'report.md'),'utf8'),'keep');
});
test('unavailable desktop still sweeps web and cannot exit clean',async t=>{
  const f=await fixture(t,'edit',true);const out=await runSweep(['--feature','example'],f);
  assert.equal(out.exitCode,1);assert.equal(out.report.areas[0].status,'updated');assert.equal(f.verified,true);
  assert.match(out.report.unverifiedDesktop[0].reason,/fixture desktop unavailable/);
  assert.deepEqual(out.report.unverifiedDesktop[0].subFeatures,['example']);
});
test('fatal guard stops queued agents before they start',async t=>{
  const f=await fixture(t,'commit');
  const original=f.services.loadInventory;f.services.loadInventory=async()=>{const [a]=await original();return [a,{...a,id:'second',entryPath:'docs/feature-map/second.md'}];};
  const out=await runSweep(['--feature','example','--feature','second','--concurrency','1'],f);
  assert.equal(out.exitCode,2);assert.equal(out.report.areas[1].status,'incomplete');assert.match(out.report.areas[1].reason,/Not started/);
});
test('area prompt lists its dirty files without importing unrelated checkout inventory',async t=>{
  const f=await fixture(t);await writeFile(path.join(f.repoDir,'unrelated-work.txt'),'preserve');
  const out=await runSweep(['--feature','example'],f);
  const prompt=await readFile(path.join(out.runDir,'areas/example/prompt.md'),'utf8');
  assert.equal(prompt.includes('unrelated-work.txt'),false);
  assert.ok(prompt.includes('docs/feature-map/example.md'));
  assert.equal(await readFile(path.join(f.repoDir,'unrelated-work.txt'),'utf8'),'preserve');
});
