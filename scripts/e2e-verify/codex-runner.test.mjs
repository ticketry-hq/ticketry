import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, writeFile, readFile, rm, realpath } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { runCodex } from './codex-runner.mjs';

const schema = { type: 'object', properties: { element: { type: 'string' } }, required: ['element'], additionalProperties: false };

async function fixture(t, body) {
  const repoDir = await realpath(await mkdtemp(path.join(tmpdir(), 'codex-runner-')));
  t.after(() => rm(repoDir, { recursive: true, force: true }));
  const bin = path.join(repoDir, 'bin');
  await mkdir(bin);
  await writeFile(path.join(bin, 'codex'), `#!${process.execPath}\n${body}`, { mode: 0o755 });
  return { repoDir, runDir: path.join(repoDir, 'run'), prompt: 'Read one visible element', schema, timeoutMs: 20_000, env: { PATH: `${bin}${path.delimiter}${process.env.PATH}` } };
}

async function observedEvent(eventsPath, timeoutMs = 15_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const contents = await readFile(eventsPath, 'utf8').catch(() => '');
    if (contents.endsWith('\n')) return JSON.parse(contents);
    await delay(20);
  }
  throw new Error(`Agent never emitted its readiness event within ${timeoutMs}ms`);
}

async function observedExit(pid) {
  const deadline = Date.now() + 2000;
  while (Date.now() < deadline) {
    try { process.kill(pid, 0); }
    catch (error) { if (error.code === 'ESRCH') return; throw error; }
    await delay(20);
  }
  assert.fail(`Agent descendant ${pid} remained alive after timeout cleanup`);
}

test('sandboxed agent receives authorized directories and produces a validated result with JSON events', async t => {
  const options = await fixture(t, `
    const fs = require('node:fs');
    const args = process.argv.slice(2);
    const at = flag => args[args.indexOf(flag) + 1];
    const configs = args.flatMap((v,i) => v === '-c' ? [args[i+1]] : []);
    if (args[0] !== 'exec' || at('--sandbox') !== 'workspace-write' ||
        !configs.includes('sandbox_workspace_write.network_access=true') ||
        !configs.includes('model_reasoning_effort="high"') || at('--model') !== 'test-model' ||
        !args.includes('--json') || at('-C') !== process.cwd() ||
        args.filter(v => v === '--add-dir').length !== 3 ||
        JSON.parse(fs.readFileSync(at('--output-schema'))).required[0] !== 'element') process.exit(2);
    process.stdin.on('data', chunk => { if (!chunk.toString().includes('Read one visible element')) process.exit(3); });
    process.stdin.on('end', () => {
      fs.writeFileSync(at('-o'), JSON.stringify({element:'Ticketry'}));
      process.stdout.write('{"type":"thread.started"}\\n');
    });
  `);
  const result = await runCodex({ ...options, scratchDirs: [path.join(options.repoDir, 'scratch')], stackDirs: [path.join(options.repoDir, 'stack')], model: 'test-model', reasoningEffort: 'high' });
  assert.equal(result.status, 'complete', result.reason);
  assert.deepEqual(result.result, { element: 'Ticketry' });
  assert.equal(await readFile(result.eventsPath, 'utf8'), '{"type":"thread.started"}\n');
});

test('timeout terminates the agent and a detached descendant before returning incomplete', async t => {
  const options = await fixture(t, `
    const { spawn } = require('node:child_process');
    const child = spawn(process.execPath, ['-e', "process.stdout.write('ready');setInterval(() => {}, 1000)"], {detached:true,stdio:['ignore','pipe','ignore']});
    child.stdout.once('data', () => process.stdout.write(JSON.stringify({childPid: child.pid}) + '\\n'));
    process.on('SIGTERM', () => {});
    setInterval(() => {}, 1000);
  `);
  const pending = runCodex({ ...options, timeoutMs: 10_000 });
  let ready;
  try {
    ready = await observedEvent(path.join(options.runDir, 'events.jsonl'), 9000);
    t.after(() => { try { process.kill(ready.childPid, 'SIGKILL'); } catch {} });
  }
  finally { await pending; }
  const result = await pending;
  assert.equal(result.status, 'incomplete');
  assert.match(result.reason, /timeout/i);
  await observedExit(ready.childPid);
});

test('cancellation terminates the active agent and detached descendant before returning incomplete', async t => {
  const options = await fixture(t, `
    const { spawn } = require('node:child_process');
    const child = spawn(process.execPath, ['-e', "process.stdout.write('ready');setInterval(() => {}, 1000)"], {detached:true,stdio:['ignore','pipe','ignore']});
    child.stdout.once('data', () => process.stdout.write(JSON.stringify({agentPid: process.pid, childPid: child.pid}) + '\\n'));
    process.stderr.write('active agent');
    setInterval(() => {}, 1000);
  `);
  const controller = new AbortController();
  const pending = runCodex({ ...options, timeoutMs: 3000, signal: controller.signal });
  const ready = await observedEvent(path.join(options.runDir, 'events.jsonl'), 2500);
  t.after(() => { for (const pid of [ready.agentPid, ready.childPid]) { try { process.kill(pid, 'SIGKILL'); } catch {} } });
  controller.abort(new Error('Checkout guard rejected edits'));
  const result = await pending;
  assert.equal(result.status, 'incomplete');
  assert.equal(result.cancelled, true);
  assert.match(result.reason, /cancelled.*Checkout guard rejected edits/);
  await observedExit(ready.agentPid);
  await observedExit(ready.childPid);
  assert.equal(await readFile(result.stderrPath, 'utf8'), 'active agent');
});

test('an already cancelled run never launches an agent', async t => {
  const options = await fixture(t, `
    require('node:fs').writeFileSync('spawned', 'agent started');
  `);
  const controller = new AbortController();
  controller.abort(new Error('Interrupted by SIGINT'));
  const result = await runCodex({ ...options, signal: controller.signal });
  assert.equal(result.status, 'incomplete');
  assert.equal(result.cancelled, true);
  assert.match(result.reason, /Interrupted by SIGINT/);
  await assert.rejects(readFile(path.join(options.repoDir, 'spawned')), { code: 'ENOENT' });
  await assert.rejects(readFile(path.join(options.runDir, 'output-schema.json')), { code: 'ENOENT' });
});

test('JSON events are persisted while the agent is still running', async t => {
  const options = await fixture(t, `
    const fs = require('node:fs');
    process.stdout.write('{"type":"thread.started"}\\n');
    const poll = setInterval(() => {
      if (!fs.existsSync('release')) return;
      clearInterval(poll);
      const args = process.argv.slice(2);
      fs.writeFileSync(args[args.indexOf('-o') + 1], '{"element":"Ready"}');
    }, 10);
  `);
  const pending = runCodex(options);
  let event, result;
  try { event = await observedEvent(path.join(options.runDir, 'events.jsonl')); }
  finally {
    await writeFile(path.join(options.repoDir, 'release'), '');
    result = await pending;
  }
  assert.deepEqual(event, {type:'thread.started'});
  assert.equal(result.status, 'complete');
});

for (const [name, contents] of [
  ['missing', undefined], ['malformed', '{'], ['invalid type', '{"element":42}'],
  ['missing required field', '{}'], ['unapproved field', '{"element":"Ready","extra":true}'],
]) {
  test(`${name} result is incomplete`, async t => {
    const options = await fixture(t, `
      const fs = require('node:fs');
      const args = process.argv.slice(2);
      const contents = ${JSON.stringify(contents) ?? 'undefined'};
      if (contents !== undefined) fs.writeFileSync(args[args.indexOf('-o') + 1], contents);
    `);
    const result = await runCodex(options);
    assert.equal(result.status, 'incomplete');
    assert.match(result.reason, /result/i);
  });
}

test('a previous successful result cannot mask an agent that produces no result', async t => {
  const options = await fixture(t, 'process.exit(0);');
  await mkdir(options.runDir);
  await writeFile(path.join(options.runDir, 'result.json'), '{"element":"Old result"}');
  assert.equal((await runCodex(options)).status, 'incomplete');
});

test('a failing agent is incomplete even when it wrote a valid result', async t => {
  const options = await fixture(t, `
    const fs = require('node:fs');
    const args = process.argv.slice(2);
    fs.writeFileSync(args[args.indexOf('-o') + 1], '{"element":"Partial"}');
    process.stderr.write('agent failed');
    process.exit(7);
  `);
  const result = await runCodex(options);
  assert.equal(result.status, 'incomplete');
  assert.match(result.reason, /code 7/);
  assert.equal(await readFile(result.stderrPath, 'utf8'), 'agent failed');
});

test('missing Codex executable is incomplete', async t => {
  const options = await fixture(t, '');
  const result = await runCodex({ ...options, env: { PATH: options.runDir } });
  assert.equal(result.status, 'incomplete');
  assert.match(result.reason, /ENOENT/);
});
