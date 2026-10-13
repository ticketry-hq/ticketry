import test from 'node:test';
import assert from 'node:assert/strict';
import { fork } from 'node:child_process';
import { appendFileSync } from 'node:fs';
import { mkdtemp, writeFile, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { runSweep } from './orchestrator.mjs';
import { fullSweepFixture } from './full-sweep-fixture.mjs';

test('concurrent worker guard rejection cancels active agents before they can write', async t => {
  const f = await fullSweepFixture(t, {
    count: 3,
    files: { 'protected.txt': 'original\n' },
    agentWaitFor: {
      'area-0': { kind: 'agent-start', id: 'area-1' },
      'area-1': { kind: 'guard-handled' },
    },
    writes: {
      'area-0': { 'protected.txt': 'unauthorized\n' },
      'area-1': { 'docs/feature-map/area-1.md': 'too late\n' },
    },
  });
  f.services.progress = line => {
    if (/^area-0: incomplete after /.test(line)) {
      appendFileSync(path.join(f.repoDir, 'bin/events.jsonl'), JSON.stringify({ kind: 'guard-handled' }) + '\n');
    }
  };
  const out = await runSweep(['--concurrency', '2'], f);
  assert.equal(out.exitCode, 2);
  const events = await f.events();
  const active = events.find(event => event.kind === 'agent-start' && event.id === 'area-1');
  assert.ok(active, 'the concurrent agent must be executing when the guard rejects');
  assert.equal(events.some(event => event.kind === 'agent-stop' && event.id === 'area-1'), false,
    'the cancelled agent must not reach its delayed write');
  assert.throws(() => process.kill(active.pid, 0), { code: 'ESRCH' });
  assert.equal(events.some(event => event.kind === 'agent-start' && ['area-2', 'reconciler'].includes(event.id)), false);
  assert.equal(out.report.aborted, true);
  assert.equal(out.report.verification.length, 0);
  assert.equal(events.filter(event => event.kind === 'web-release').length, 2);
});

async function waitForAgent(eventsPath) {
  const deadline = Date.now() + 10_000;
  while (Date.now() < deadline) {
    const events = (await readFile(eventsPath, 'utf8')).trim().split('\n').filter(Boolean).map(JSON.parse);
    const agent = events.find(event => event.kind === 'agent-start');
    if (agent) return agent;
    await delay(20);
  }
  throw new Error('The isolated sweep did not start its agent');
}

for (const [signal, exitCode] of [['SIGINT', 130], ['SIGTERM', 143]]) {
  test(`${signal} during report finalization is preserved in the returned and persisted report`, async t => {
    const f = await fullSweepFixture(t, { count: 1 });
    f.services.progress = line => { if (line.startsWith('Exit ')) process.emit(signal); };
    const out = await runSweep(['--feature', 'area-0'], f);
    assert.equal(out.exitCode, exitCode);
    assert.equal(out.report.interrupted, true);
    assert.equal(out.report.signal, signal);
    const persisted = JSON.parse(await readFile(path.join(out.runDir, 'report.json'), 'utf8'));
    assert.equal(persisted.interrupted, true);
    assert.equal(persisted.exitCode, exitCode);
  });

  test(`${signal} during an active sweep awaits agent cleanup and preserves interruption report`, async t => {
    const runnerDir = await mkdtemp(path.join(tmpdir(), 'sweep-signal-'));
    t.after(() => rm(runnerDir, { recursive: true, force: true }));
    const script = path.join(runnerDir, 'runner.mjs');
    const outcomePath = path.join(runnerDir, 'outcome.json');
    await writeFile(script, `
import { writeFile } from 'node:fs/promises';
import { fullSweepFixture } from ${JSON.stringify(new URL('./full-sweep-fixture.mjs', import.meta.url).href)};
import { runSweep } from ${JSON.stringify(new URL('./orchestrator.mjs', import.meta.url).href)};
const f = await fullSweepFixture({ after() {} }, {
  count: 1, behavior: { 'area-0': 'slow' },
  agentWaitFor: { 'area-0': { kind: 'signal-sent' } },
  writes: { 'area-0': { 'docs/feature-map/area-0.md': 'delayed write\\n' } },
});
process.send({ repoDir: f.repoDir });
const out = await runSweep(['--feature', 'area-0'], f);
await writeFile(${JSON.stringify(outcomePath)}, JSON.stringify(out));
process.exitCode = out.exitCode;
`);
    const child = fork(script, { silent: true });
    child.stdout.resume();
    child.stderr.resume();
    const ended = new Promise(resolve => child.once('close', (code, signal) => resolve({ code, signal })));
    let repoDir;
    t.after(async () => {
      if (child.exitCode === null && child.signalCode === null) child.kill('SIGKILL');
      if (repoDir) {
        const rows = (await readFile(path.join(repoDir, 'bin/events.jsonl'), 'utf8')).trim().split('\n').filter(Boolean).map(JSON.parse);
        for (const row of rows.filter(row => row.kind === 'agent-start')) {
          try { process.kill(row.pid, 'SIGKILL'); } catch (error) { if (error.code !== 'ESRCH') throw error; }
        }
        await rm(repoDir, { recursive: true, force: true });
      }
    });
    const ready = await new Promise((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error('Isolated fixture startup timed out')), 10_000);
      child.once('message', message => { clearTimeout(timeout); resolve(message); });
      child.once('error', error => { clearTimeout(timeout); reject(error); });
    });
    repoDir = ready.repoDir;
    const eventsPath = path.join(repoDir, 'bin/events.jsonl');
    const active = await waitForAgent(eventsPath);
    child.kill(signal);
    appendFileSync(eventsPath, JSON.stringify({ kind: 'signal-sent' }) + '\n');
    let timeout;
    const termination = await Promise.race([ended, new Promise((_, reject) => {
      timeout = setTimeout(() => reject(new Error('Sweep did not finish after interruption')), 10_000);
    })]).finally(() => clearTimeout(timeout));
    assert.equal(termination.code, exitCode, 'the command must retain the conventional interruption exit code');
    const out = JSON.parse(await readFile(outcomePath, 'utf8'));
    assert.equal(out.exitCode, exitCode);
    assert.equal(out.report.interrupted, true);
    assert.equal(out.report.signal, signal);
    assert.throws(() => process.kill(active.pid, 0), { code: 'ESRCH' });
    const events = (await readFile(eventsPath, 'utf8')).trim().split('\n').filter(Boolean).map(JSON.parse);
    assert.equal(events.some(event => event.kind === 'agent-stop'), false, 'interrupted agents must not perform their delayed write');
    assert.equal(events.filter(event => event.kind === 'web-release').length, 1);
    assert.equal(out.report.verification.length, 0);
    const persisted = JSON.parse(await readFile(path.join(out.runDir, 'report.json'), 'utf8'));
    assert.equal(persisted.interrupted, true);
    assert.equal(persisted.exitCode, exitCode);
  });
}
