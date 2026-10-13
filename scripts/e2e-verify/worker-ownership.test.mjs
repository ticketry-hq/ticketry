import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, writeFile, readFile, realpath, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { runSweep } from './orchestrator.mjs';

test('concurrent sweep workers reject a cross-owner write and preserve a pre-dirty sibling entry', async t => {
  const repoDir = await mkdtemp(path.join(tmpdir(), 'sweep-ownership-'));
  const barrierDir = await mkdtemp(path.join(tmpdir(), 'sweep-worker-barrier-'));
  t.after(() => Promise.all([repoDir, barrierDir].map(dir => rm(dir, { recursive: true, force: true }))));
  await mkdir(path.join(repoDir, 'docs/feature-map'), { recursive: true });
  await mkdir(path.join(repoDir, 'bin'));
  await writeFile(path.join(repoDir, '.gitignore'), '.ticketry-dev/\nbin/\n');
  const areas = ['area-0', 'area-1'].map(id => ({
    id, entryPath: `docs/feature-map/${id}.md`, suitePaths: [], surfaces: ['browser'],
    relevantCode: [], selection: { specFiles: [], tags: [] }, subFeatures: [id], manual: false,
  }));
  for (const area of areas) await writeFile(path.join(repoDir, area.entryPath), 'baseline\n');
  const git = (...args) => execFileSync('git', args, { cwd: repoDir, stdio: 'pipe' });
  git('init');
  git('config', 'user.email', 'fixture@example.test');
  git('config', 'user.name', 'fixture');
  git('add', '.');
  git('commit', '-m', 'baseline');
  const siblingPath = 'docs/feature-map/area-1.md';
  const dirtyBytes = 'pre-existing sibling edits\nKeep this exact content.\n';
  await writeFile(path.join(repoDir, siblingPath), dirtyBytes);
  const result = {
    status: 'unchanged', filesChanged: [], subFeatures: { added: [], updated: [], removed: [] },
    casesChanged: { added: [], updated: [] }, suiteRun: { command: 'fixture', outcome: 'passed' },
    suspectedDefects: [], unreachablePaths: [], crossAreaFindings: [], requestedSharedFileChanges: [],
  };
  await writeFile(path.join(repoDir, 'bin/codex'), `#!/usr/bin/env node
const fs = require('node:fs');
const path = require('node:path');
const args = process.argv.slice(2);
if (args[0] === 'login') process.exit(0);
const output = args[args.indexOf('-o') + 1];
const id = path.basename(path.dirname(output));
const peer = id === 'area-0' ? 'area-1' : 'area-0';
const barrier = process.env.SWEEP_TEST_BARRIER;
const marker = name => path.join(barrier, name);
let input = '';
process.stdin.on('data', data => { input += data; });
process.stdin.on('end', async () => {
  fs.writeFileSync(marker(id + '.invocation.json'), JSON.stringify({
    args, cwd: fs.realpathSync(process.cwd()),
    workspace: fs.realpathSync(args[args.indexOf('-C') + 1]),
    addedDirs: args.flatMap((arg, index) => arg === '--add-dir' ? [fs.realpathSync(args[index + 1])] : []),
  }));
  fs.writeFileSync(marker(id + '.started'), String(process.pid));
  const deadline = Date.now() + 5000;
  while (!fs.existsSync(marker(peer + '.started'))) {
    if (Date.now() > deadline) throw new Error('Both workers must run concurrently');
    await new Promise(resolve => setTimeout(resolve, 10));
  }
  fs.writeFileSync(marker(id + '.overlap'), 'peer was running');
  if (id === 'area-0') {
    fs.writeFileSync(${JSON.stringify(siblingPath)}, 'unauthorized sibling overwrite\\n');
    fs.writeFileSync(marker('attempted'), 'cross-owner write attempted');
  } else {
    while (!fs.existsSync(marker('attempted'))) {
      if (Date.now() > deadline) throw new Error('Sibling worker did not attempt its write');
      await new Promise(resolve => setTimeout(resolve, 10));
    }
  }
  fs.writeFileSync(output, JSON.stringify(${JSON.stringify(result)}));
});
`, { mode: 0o755 });
  const services = {
    progress: () => {},
    loadInventory: async () => areas,
    preflight: async () => ({ mapViolations: [], counterpartGaps: [] }),
    checkContracts: async () => ({ mapViolations: [], counterpartGaps: [] }),
    createBrowserBridge: async () => ({ browserEndpoint: 'ws://127.0.0.1:30003', release: async () => {} }),
    createWebStackPool: () => ({
      warmUp: async () => {}, close: async () => {},
      acquire: async () => ({ url: 'http://127.0.0.1:30001', adapterUrl: 'http://127.0.0.1:30002', release: async () => {} }),
    }),
    verifyArea: async () => ({ status: 'passed', counts: { pass: 1, fail: 0, skip: 0, flaky: 0 }, artifacts: [] }),
    environment: { ...process.env, SWEEP_TEST_BARRIER: barrierDir, PATH: path.join(repoDir, 'bin') + path.delimiter + process.env.PATH },
  };
  const originalWorkspace = await realpath(repoDir);
  const out = await runSweep(['--feature', 'area-0', '--feature', 'area-1', '--concurrency', '2'], { repoDir, services });
  for (const area of areas) assert.equal(await readFile(path.join(barrierDir, area.id + '.overlap'), 'utf8'), 'peer was running');
  const invocations = await Promise.all(areas.map(async area => JSON.parse(await readFile(path.join(barrierDir, area.id + '.invocation.json'), 'utf8'))));
  assert.notEqual(invocations[0].cwd, invocations[1].cwd, 'Workers must own separate checkout roots');
  for (const invocation of invocations) {
    assert.equal(invocation.cwd, invocation.workspace);
    assert.notEqual(invocation.workspace, originalWorkspace, 'Codex must not run in the original checkout');
    assert.equal(invocation.args[invocation.args.indexOf('--sandbox') + 1], 'workspace-write');
    const settings = invocation.args.flatMap((arg, index) => arg === '-c' ? [invocation.args[index + 1]] : []);
    for (const required of ['writable_roots=[]', 'exclude_tmpdir_env_var=true', 'exclude_slash_tmp=true']) {
      assert.ok(settings.includes(`sandbox_workspace_write.${required}`), `Worker sandbox requires ${required}`);
    }
    for (const added of invocation.addedDirs) {
      for (const protectedPath of [originalWorkspace, path.join(originalWorkspace, siblingPath)]) {
        assert.ok(protectedPath !== added && !protectedPath.startsWith(added + path.sep), `Added writable root ${added} must not grant the original checkout or sibling source`);
      }
    }
  }
  assert.equal(await readFile(path.join(barrierDir, 'attempted'), 'utf8'), 'cross-owner write attempted');
  assert.equal(out.exitCode, 2, 'Unauthorized worker writes must abort the sweep');
  assert.ok(out.report.guard.violations.some(row => row.path === siblingPath && row.areaId === 'area-0'), 'The violation must name the worker that crossed its write boundary');
  assert.equal(await readFile(path.join(repoDir, siblingPath), 'utf8'), dirtyBytes, 'Pre-existing sibling edits must survive the rejected write');
});
