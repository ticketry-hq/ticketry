import { mkdtemp, mkdir, writeFile, readFile, rm, appendFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { createDesktopSlot } from './desktop-slot.mjs';

const areaResult = { status: 'unchanged', filesChanged: [], subFeatures: { added: [], updated: [], removed: [] }, casesChanged: { added: [], updated: [] }, suiteRun: { command: 'fixture', outcome: 'passed' }, suspectedDefects: [], unreachablePaths: [], crossAreaFindings: [], requestedSharedFileChanges: [] };
const checked = () => ({ mapViolations: [], counterpartGaps: [] });
const verified = async () => ({ status: 'verified', exitCode: 0, counts: { pass: 1, fail: 0, skip: 0, flaky: 0 }, artifacts: [] });

export async function fullSweepFixture(t, { count = 4, desktop = false, behavior = {}, agentWaitFor = {}, acquireFailure = false, baseline = checked(), files = {}, writes = {}, results = {}, configureAreas = areas => areas, refreshedInventory } = {}) {
  const repoDir = await mkdtemp(path.join(tmpdir(), 'full-sweep-'));
  t.after(() => rm(repoDir, { recursive: true, force: true }));
  await mkdir(path.join(repoDir, 'bin'));
  await mkdir(path.join(repoDir, 'docs/feature-map'), { recursive: true });
  await writeFile(path.join(repoDir, '.gitignore'), '.ticketry-dev/\nbin/\n');
  const areas = configureAreas(Array.from({ length: count }, (_, index) => ({ id: `area-${index}`, entryPath: `docs/feature-map/area-${index}.md`, suitePaths: [], relevantCode: ['docs/feature-map/'], surfaces: desktop ? ['browser', 'desktop'] : ['browser'], manual: false, subFeatures: [], selection: { specFiles: [], tags: [] } })));
  for (const area of areas) await writeFile(path.join(repoDir, area.entryPath), 'fixture\n');
  for (const [name, contents] of Object.entries(files)) {
    await mkdir(path.dirname(path.join(repoDir, name)), { recursive: true });
    await writeFile(path.join(repoDir, name), contents);
  }
  for (const args of [['init'], ['config', 'user.email', 'fixture@example.test'], ['config', 'user.name', 'fixture'], ['add', '.'], ['commit', '-m', 'baseline']]) execFileSync('git', args, { cwd: repoDir, stdio: 'pipe' });
  const logPath = path.join(repoDir, 'bin/events.jsonl');
  const log = async (event) => appendFile(logPath, `${JSON.stringify({ ...event, time: Date.now() })}\n`);
  await writeFile(logPath, '');
  const executable = `#!${process.execPath}
const fs=require('node:fs');
const log=event=>fs.appendFileSync(${JSON.stringify(logPath)},JSON.stringify({...event,time:Date.now(),pid:process.pid})+'\\n');
let prompt='';process.stdin.on('data',part=>prompt+=part);process.stdin.on('end',()=>{
  const id=prompt.match(/^Sweep feature area ([a-z0-9-]+)/)?.[1]??'reconciler';
  const behavior=${JSON.stringify(behavior)}[id];
  log({kind:'agent-start',id,env:{frontend:process.env.TICKETRY_E2E_FRONTEND_PORT,adapter:process.env.TICKETRY_E2E_ADAPTER_PORT},prompt});
  if(behavior==='timeout'){setInterval(()=>{},1000);return;}
  const finish=()=>setTimeout(()=>{
    log({kind:'agent-stop',id});
    if(behavior==='fail'){process.exitCode=1;return;}
    const args=process.argv.slice(2);
    const writes=${JSON.stringify(writes)}[id]??{};
    for(const [name,contents] of Object.entries(writes)){fs.mkdirSync(require('node:path').dirname(name),{recursive:true});fs.writeFileSync(name,contents);}
    const result=id==='reconciler'?{status:'unchanged',filesChanged:[],unresolved:[]}:${JSON.stringify(areaResult)};
    Object.assign(result,${JSON.stringify(results)}[id]??{});
    if(Object.keys(writes).length){result.status='updated';result.filesChanged=Object.keys(writes).map(path=>({path,reason:'inventory repair'}));}
    fs.writeFileSync(args[args.indexOf('-o')+1],JSON.stringify(result));
  },behavior==='slow'?800:150);
  const barrier=${JSON.stringify(agentWaitFor)}[id];
  if(!barrier){finish();return;}
  const waiting=setInterval(()=>{
    const events=fs.readFileSync(${JSON.stringify(logPath)},'utf8').trim().split('\\n').filter(Boolean).map(line=>JSON.parse(line));
    if(events.some(event=>Object.entries(barrier).every(([key,value])=>event[key]===value))){clearInterval(waiting);finish();}
  },20);
});
`;
  await writeFile(path.join(repoDir, 'bin/codex'), executable, { mode: 0o755 });
  let leaseId = 0, acquires = 0;
  let inventoryReads = 0;
  const services = {
    preflight: async () => baseline,
    loadInventory: async () => inventoryReads++ === 0 || !refreshedInventory ? areas : refreshedInventory(areas),
    checkContracts: async () => checked(), progress: () => {},
    createBrowserBridge: async () => ({ browserEndpoint: 'ws://127.0.0.1:32003', release: async () => {} }),
    createDesktopSlot: () => { throw new Error('Fixture must enable its disposable fake desktop'); },
    createWebStackPool: () => ({ warmUp: async () => {}, close: async () => {}, acquire: async () => {
      if (acquireFailure && acquires++ === 0) throw new Error('isolated web stack acquisition failed');
      const id = ++leaseId, port = 33000 + id * 2;
      await log({ kind: 'web-acquire', id });
      return { url: `http://127.0.0.1:${port}`, adapterUrl: `http://127.0.0.1:${port + 1}`, temporaryDir: repoDir, release: async () => log({ kind: 'web-release', id }) };
    } }),
    verifyArea: verified,
    verifyFullSuite: async () => ({ ...await verified(), complete: true, filtered: false }),
    verifyStudioTests: async () => ({ status: 'passed', exitCode: 0, artifacts: [] }),
    environment: { ...process.env, PATH: path.join(repoDir, 'bin') + path.delimiter + process.env.PATH },
  };
  if (desktop) {
    const binary = path.join(repoDir, 'bin/desktop');
    await writeFile(binary, `#!${process.execPath}\nrequire('node:net').createServer().listen(Number(process.env.TAURI_WEBDRIVER_PORT),'127.0.0.1');\n`, { mode: 0o755 });
    const tmux = path.join(repoDir, 'bin/tmux');
    await writeFile(tmux, '#!/bin/sh\nexit 0\n', { mode: 0o755 });
    services.createDesktopSlot = () => {
      const slot = createDesktopSlot({ platform: 'darwin', build: async () => {}, binary, hookBinary: binary, tmux, installationBase: path.join(repoDir, 'bin'), stageResources: () => {} });
      return { warmUp: () => slot.warmUp(), close: () => slot.close(), acquire: async () => {
        const lease = await slot.acquire();
        await log({ kind: 'desktop-acquire', id: lease.root });
        const release = lease.release;
        return { ...lease, release: async () => { await log({ kind: 'desktop-release', id: lease.root }); await release(); } };
      } };
    };
  }
  return { repoDir, services, events: async () => (await readFile(logPath, 'utf8')).trim().split('\n').filter(Boolean).map(line => JSON.parse(line)) };
}
