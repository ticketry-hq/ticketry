import assert from 'node:assert/strict';
import test from 'node:test';
import { createDesktopSlot } from './desktop-slot.mjs';

test('desktop slot explains unavailable platforms without building', async () => {
  let builds = 0;
  const slot = createDesktopSlot({ platform: 'linux', build: async () => builds++ });
  assert.deepEqual(await slot.acquire(), { status: 'unavailable', reason: 'Desktop acceptance requires macOS (received linux)' });
  assert.equal(builds, 0);
  await slot.close();
});

test('failed desktop builds are reported and never retried within a slot', async () => {
  let builds = 0;
  const slot = createDesktopSlot({ platform: 'darwin', build: async () => { builds++; throw new Error('compiler failed'); } });
  assert.deepEqual(await slot.warmUp(), { status: 'unavailable', reason: 'Desktop build failed: compiler failed' });
  assert.deepEqual(await slot.acquire(), { status: 'unavailable', reason: 'Desktop build failed: compiler failed' });
  assert.equal(builds, 1);
  await slot.close();
});

import { mkdtempSync, writeFileSync, existsSync, readFileSync, rmSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';

test('desktop slot serializes disposable installations, builds once and removes private tmux on release', async () => {
  const isolationKeys = ['MUXED_DATA_DIR', 'TICKETRY_DATA_DIR', 'TICKETRY_PRODUCT_DATA_DIR', 'MUXED_TMUX_SOCKET', 'TMUX_TMPDIR'];
  const previous = Object.fromEntries(isolationKeys.map((key) => [key, process.env[key]]));
  for (const key of isolationKeys) process.env[key] = '/hostile/live-profile';
  const fixture = mkdtempSync(path.join(os.tmpdir(), 'desktop-slot-test-'));
  const binary = path.join(fixture, 'ticketry');
  const tmux = path.join(fixture, 'tmux');
  const marker = path.join(fixture, 'cleanup');
  writeFileSync(binary, `#!${process.execPath}\nrequire('node:fs').writeFileSync(require('node:path').join(process.env.MUXED_DATA_DIR,'child-env.json'),JSON.stringify(process.env));\nrequire('node:net').createServer().listen(Number(process.env.TAURI_WEBDRIVER_PORT),'127.0.0.1');\n`, { mode: 0o755 });
  writeFileSync(tmux, `#!/bin/sh\nprintf '%s\\n' "$TMUX_TMPDIR $*" >> '${marker}'\n`, { mode: 0o755 });
  let builds = 0;
  const slot = createDesktopSlot({ platform: 'darwin', build: async () => builds++, binary, hookBinary: binary, tmux,
    installationBase: fixture, stageResources: () => {} });
  try {
    const first = await slot.acquire();
    assert.equal(first.status, 'ready');
    assert.equal(existsSync(first.dataDirectory), true);
    for (const key of ['MUXED_DATA_DIR', 'TICKETRY_DATA_DIR', 'TICKETRY_PRODUCT_DATA_DIR']) assert.equal(first.environment[key], first.dataDirectory);
    assert.equal(first.environment.TMUX_TMPDIR, first.tmuxDirectory);
    assert.equal(first.environment.MUXED_TMUX_SOCKET, 'ticketry-e2e');
    const childEnvironment = JSON.parse(readFileSync(path.join(first.dataDirectory, 'child-env.json'), 'utf8'));
    for (const key of isolationKeys) assert.equal(childEnvironment[key], first.environment[key]);
    const approvals = JSON.parse(readFileSync(path.join(first.dataDirectory, 'approved-executables.json'), 'utf8'));
    assert.equal(approvals.tools[0].tool, 'codex');
    assert.ok(approvals.tools[0].path.startsWith(first.root));
    const nextPromise = slot.acquire();
    await first.release();
    assert.equal(existsSync(first.root), false);
    const next = await nextPromise;
    assert.notEqual(next.root, first.root);
    await slot.close();
    assert.equal(existsSync(next.root), false);
    assert.equal(builds, 1);
    assert.ok(readFileSync(marker, 'utf8').includes('kill-server'));
  } finally {
    await slot.close(); rmSync(fixture, { recursive: true, force: true });
    for (const [key, value] of Object.entries(previous)) { if (value === undefined) delete process.env[key]; else process.env[key] = value; }
  }
});

import { EventEmitter } from 'node:events';
import { setTimeout as delay } from 'node:timers/promises';

for (const termination of ['timeout', 'SIGINT', 'SIGTERM']) {
  test(`desktop slot cleans its installation and tmux after ${termination}`, async () => {
    const fixture = mkdtempSync(path.join(os.tmpdir(), 'desktop-slot-stop-'));
    const binary = path.join(fixture, 'ticketry');
    const tmux = path.join(fixture, 'tmux');
    const marker = path.join(fixture, 'cleanup');
    writeFileSync(binary, `#!${process.execPath}\nrequire('node:net').createServer().listen(Number(process.env.TAURI_WEBDRIVER_PORT),'127.0.0.1');\n`, { mode: 0o755 });
    writeFileSync(tmux, `#!/bin/sh\nprintf '%s\\n' "$TMUX_TMPDIR $*" >> '${marker}'\n`, { mode: 0o755 });
    const signals = new EventEmitter();
    const slot = createDesktopSlot({ platform: 'darwin', build: async () => {}, binary, hookBinary: binary, tmux,
      installationBase: fixture, stageResources: () => {}, timeoutMs: termination === 'timeout' ? 2_000 : 10_000,
      signalSource: signals });
    try {
      const lease = await slot.acquire();
      if (termination !== 'timeout') signals.emit(termination);
      const deadline = Date.now() + 8_000;
      while (existsSync(lease.root) && Date.now() < deadline) await delay(20);
      assert.equal(existsSync(lease.root), false);
      assert.ok(lease.child.exitCode !== null || lease.child.signalCode !== null);
      assert.ok(readFileSync(marker, 'utf8').includes(`${lease.tmuxDirectory} -L ticketry-e2e kill-server`));
    } finally { await slot.close(); rmSync(fixture, { recursive: true, force: true }); }
  });
}

test('closing a desktop slot cancels warm-up before any installation', async () => {
  let began;
  const started = new Promise((resolve) => { began = resolve; });
  const slot = createDesktopSlot({ platform: 'darwin', build: ({ signal }) => new Promise((resolve, reject) => {
    began();
    signal.addEventListener('abort', () => reject(new Error('cancelled')), { once: true });
  }) });
  const warm = slot.warmUp();
  await started;
  await slot.close();
  assert.deepEqual(await warm, { status: 'unavailable', reason: 'Desktop build failed: cancelled' });
});

test('desktop installation failure leaves no partial disposable directory', async () => {
  const fixture = mkdtempSync(path.join(os.tmpdir(), 'desktop-slot-failure-'));
  const slot = createDesktopSlot({ platform: 'darwin', build: async () => {}, binary: '/missing/desktop-binary',
    tmux: '/usr/bin/true', installationBase: fixture });
  try {
    await assert.rejects(slot.acquire(), /ENOENT/);
    assert.deepEqual((await import('node:fs')).readdirSync(fixture), []);
  } finally { await slot.close(); rmSync(fixture, { recursive: true, force: true }); }
});

import { runDesktopBuildCommand } from '../../studio/scripts/desktop-acceptance-build.mjs';
import { spawnSync } from 'node:child_process';

for (const detached of [false, true]) {
test(`cancelled desktop build kills ${detached ? 'detached' : 'grouped'} grandchildren after the leader exits`, async () => {
  const fixture = mkdtempSync(path.join(os.tmpdir(), 'desktop-build-stop-'));
  const marker = path.join(fixture, 'pid');
  const controller = new AbortController();
  const childScript = `process.on('SIGTERM',()=>{}); require('node:fs').writeFileSync(${JSON.stringify(marker)},String(process.pid)); setInterval(()=>{},1000);`;
  const parentScript = `require('node:child_process').spawn(process.execPath,['-e',${JSON.stringify(childScript)}],{stdio:'ignore',detached:${detached}});setInterval(()=>{},1000);`;
  const command = runDesktopBuildCommand(process.execPath, ['-e', parentScript], { signal: controller.signal });
  const rejected = assert.rejects(command, /cancelled/);
  let descendant;
  try {
    const deadline = Date.now() + 5_000;
    while (!existsSync(marker) && Date.now() < deadline) await delay(20);
    assert.ok(existsSync(marker), 'grandchild reached its signal handler');
    descendant = Number(readFileSync(marker, 'utf8'));
    controller.abort();
    await rejected;
    const observed = spawnSync('ps', ['-o', 'stat=', '-p', String(descendant)], { encoding: 'utf8' });
    assert.ok(observed.status === 1 || observed.stdout.trim().startsWith('Z'), 'grandchild can no longer execute');
  } finally {
    controller.abort();
    if (descendant) { try { process.kill(descendant, 'SIGKILL'); } catch {} }
    rmSync(fixture, { recursive: true, force: true });
  }
});

}

test('shared cancellation stops desktop warm-up and rejects acquisition', async () => {
  const controller = new AbortController();
  let began;const started=new Promise(resolve=>began=resolve);
  const slot=createDesktopSlot({platform:'darwin',signal:controller.signal,build:({signal})=>new Promise((resolve,reject)=>{
    began();signal.addEventListener('abort',()=>reject(signal.reason),{once:true});
  })});
  const pending=slot.acquire();const rejected=assert.rejects(pending,/sweep cancelled/);
  await started;controller.abort(new Error('sweep cancelled'));
  await rejected;await slot.close();
});
