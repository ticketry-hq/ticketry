import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtemp, mkdir, writeFile, readFile, readdir, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const cli = fileURLToPath(new URL('./cli.mjs', import.meta.url));
const orchestrator = new URL('./orchestrator.mjs', import.meta.url).href;
const result = { status: 'unchanged', filesChanged: [], subFeatures: {added:[],updated:[],removed:[]}, casesChanged:{added:[],updated:[]}, suiteRun:{command:'fixture',outcome:'not-run'}, suspectedDefects:[], unreachablePaths:[], crossAreaFindings:[], requestedSharedFileChanges:[] };

async function fixture(t, manual = false) {
  const repo = await mkdtemp(path.join(tmpdir(), 'sweep-cli-'));
  t.after(() => rm(repo, {recursive:true,force:true}));
  const put = async (name, source, executable = false) => {
    await mkdir(path.dirname(path.join(repo,name)), {recursive:true});
    await writeFile(path.join(repo,name), source, executable ? {mode:0o755} : undefined);
  };
  await put('.gitignore', '.ticketry-dev/\nnode_modules/\nbin/\nharness.mjs\n');
  await put('docs/feature-map/README.md', '# Areas\n- [Example](example.md)\n');
  await put('docs/feature-map/example.md', `# Example\nSurfaces: ${manual ? 'manual' : 'browser'}\n\n## Relevant code\n- \`product/code.txt\`\n`);
  await put('product/code.txt', 'source\n');
  await put('studio/package.json', '{}');
  await put('studio/src/test/feature-map/featureSuites.mjs', `export function deriveFeatureRegistry(){return {features:[{id:'example',path:'docs/feature-map/example.md',suitePath:null,subFeatures:['example'],suite:${manual ? "{exclusion:'manual',reason:'manual fixture'}" : 'null'}}]};}`);
  await put('studio/src/test/feature-map/markdown.mjs', 'export function markdownLinks(){return [];} export function linkPath(link){return link.split("#")[0];}');
  await put('studio/src/test/feature-map/checkFeatureMap.ts', "export function checkFeatureMap(){return [{rule:'fixture-baseline',message:'baseline remains visible'}];}");
  await put('studio/src/test/feature-map/checkFeatureSuites.mjs', 'export function checkFeatureSuites(){return [];}');
  await put('node_modules/playwright/index.js', `exports.chromium={executablePath:()=>${JSON.stringify(process.execPath)}};`);
  await put('bin/tmux', '#!/usr/bin/env node\nconsole.log("tmux fixture");\n', true);
  await put('bin/bun', '#!/usr/bin/env node\nconst cp=require("node:child_process");if(process.argv[2]==="--version"){console.log("fixture");process.exit(0);}const child=cp.spawnSync(process.execPath,["--input-type=module","--eval",process.argv[3]],{stdio:"inherit"});process.exit(child.status??2);\n', true);
  const agentResult = manual ? {...result,status:'updated',filesChanged:[{path:'docs/feature-map/example.md',reason:'Comparison recorded'}]} : result;
  await put('bin/codex', `#!/usr/bin/env node\nconst fs=require('node:fs');const args=process.argv.slice(2);if(args[0]==='login'){fs.mkdirSync('.ticketry-dev',{recursive:true});fs.appendFileSync('.ticketry-dev/login-calls','login\\n');process.exit(0);}fs.appendFileSync(require('node:path').join(require('node:path').dirname(args[args.indexOf('-o')+1]),'paid-calls'),'exec\\n');let data='';process.stdin.on('data',chunk=>data+=chunk);process.stdin.on('end',()=>{${manual ? "fs.appendFileSync('docs/feature-map/example.md','\\nFixture comparison completed\\n');" : ''}fs.writeFileSync(args[args.indexOf('-o')+1],JSON.stringify(${JSON.stringify(agentResult)}));});\n`, true);
  await put('harness.mjs', `import {runSweep} from ${JSON.stringify(orchestrator)};const outcome=await runSweep(process.argv.slice(2),{services:{createBrowserBridge:async()=>({browserEndpoint:'ws://127.0.0.1:30003',release:async()=>{}}),createWebStackPool:()=>({warmUp:async()=>{},acquire:async()=>({url:'http://127.0.0.1:30001',adapterUrl:'http://127.0.0.1:30002',release:async()=>{}}),close:async()=>{}})}});process.exitCode=outcome.exitCode;`);
  const git = (...args) => execFileSync('git',args,{cwd:repo,stdio:'pipe'});
  git('init','-q');git('config','user.name','Fixture');git('config','user.email','fixture@example.test');git('add','.');git('commit','-qm','baseline');
  return { repo, env:{...process.env,PATH:path.join(repo,'bin')+path.delimiter+process.env.PATH} };
}

async function readReport(repo) {
  const root = path.join(repo,'.ticketry-dev/e2e-verify');
  const [run] = await readdir(root);
  return JSON.parse(await readFile(path.join(root,run,'report.json'),'utf8'));
}

test('subprocess resolves fixture inventory and executes real preflight/contracts before fake paid agent', async t => {
  const {repo,env} = await fixture(t);
  const command = spawnSync(process.execPath,['harness.mjs','--feature','example'],{cwd:repo,env,encoding:'utf8'});
  assert.equal(command.status,1,command.stdout + command.stderr);
  const report = await readReport(repo);
  assert.equal(report.areas[0].status,'unchanged');
  assert.equal(report.baseline.mapViolations[0].rule,'fixture-baseline');
  assert.deepEqual(report.after,report.baseline);
  assert.equal(await readFile(path.join(path.dirname(report.areas[0].artifacts[0]),'paid-calls'),'utf8'),'exec\n');
  assert.equal(await readFile(path.join(repo,'.ticketry-dev/login-calls'),'utf8'),'login\n');
});

test('unknown fixture area aborts before login or paid execution', async t => {
  const {repo,env} = await fixture(t);
  const command = spawnSync(process.execPath,['harness.mjs','--feature','missing'],{cwd:repo,env,encoding:'utf8'});
  assert.equal(command.status,2,command.stdout + command.stderr);
  const report = await readReport(repo);
  assert.match(report.abortReason,/Unknown area id: missing/);
  assert.deepEqual(report.areas,[]);
  await assert.rejects(readFile(path.join(repo,'.ticketry-dev/paid-calls')), {code:'ENOENT'});
  await assert.rejects(readFile(path.join(repo,'.ticketry-dev/login-calls')), {code:'ENOENT'});
});

test('manual fixture edit uses real inventory and post-run contracts without a stack', async t => {
  const {repo,env} = await fixture(t,true);
  const command = spawnSync(process.execPath,['harness.mjs','--feature','example'],{cwd:repo,env,encoding:'utf8'});
  assert.equal(command.status,1,command.stdout + command.stderr);
  const report = await readReport(repo);
  assert.equal(report.areas[0].status,'updated');
  assert.equal(report.areas[0].manual,true);
  assert.deepEqual(report.verification,[]);
  assert.deepEqual(report.after,report.baseline);
  assert.equal(report.manualAreas[0].id,'example');
  assert.deepEqual(report.guard.violations,[]);
  assert.equal(report.changedFiles.find(file=>file.path==='docs/feature-map/example.md').change,'modified');
});

test('actual CLI rejects unknown flags with persisted abort report', async t => {
  const {repo,env} = await fixture(t);
  const command = spawnSync(process.execPath,[cli,'--dry-run'],{cwd:repo,env,encoding:'utf8'});
  assert.equal(command.status,2,command.stdout + command.stderr);
  const report = await readReport(repo);
  assert.match(report.abortReason,/Unknown option: --dry-run/);
  assert.equal(report.exitCode,2);
  await assert.rejects(readFile(path.join(repo,'.ticketry-dev/paid-calls')), {code:'ENOENT'});
});
