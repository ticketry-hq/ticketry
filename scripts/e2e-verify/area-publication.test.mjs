import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { publishAreaFiles } from './area-publication.mjs';
import { createAreaWorkspace } from './area-workspace.mjs';

async function fixture(t) {
  const root = await fs.mkdtemp(path.join(tmpdir(), 'area-publication-test-'));
  t.after(() => fs.rm(root, { recursive: true, force: true }));
  const repoDir = path.join(root, 'repo'), runDir = path.join(root, 'run'), outputs = path.join(root, 'outputs');
  for (const dir of [repoDir, runDir, outputs]) await fs.mkdir(dir);
  const original = {}, files = [];
  for (const name of ['map.md', 'suite.mjs']) {
    await fs.writeFile(path.join(repoDir, name), 'original');
    await fs.writeFile(path.join(outputs, name), 'worker');
    const stat = await fs.stat(path.join(repoDir, name));
    original[name] = { hash: createHash('sha256').update('original').digest('hex'), kind: 'file', mode: stat.mode & 0o777 };
    files.push({ path: name, change: 'modified' });
  }
  return { repoDir, runDir, outputs, files, original };
}

test('editor save during staging survives and is preserved in durable recovery', async t => {
  const options = await fixture(t);
  const io = { ...fs, async copyFile(...args) {
    await fs.copyFile(...args);
    await fs.writeFile(path.join(options.repoDir, 'map.md'), 'editor save');
  } };
  await assert.rejects(publishAreaFiles(options, io), /Source changed during publication/);
  assert.equal(await fs.readFile(path.join(options.repoDir, 'map.md'), 'utf8'), 'editor save');
  assert.equal(await fs.readFile(path.join(options.runDir, 'publication/0'), 'utf8'), 'editor save');
  assert.equal(await fs.readFile(path.join(options.outputs, 'map.md'), 'utf8'), 'worker');
  assert.equal(JSON.parse(await fs.readFile(path.join(options.runDir, 'publication/manifest.json'))).status, 'interrupted');
});

test('cancellation after first replacement waits for complete publication', async t => {
  const options = await fixture(t), controller = new AbortController();
  options.signal = controller.signal;
  const io = { ...fs, async link(...args) { await fs.link(...args); controller.abort(); } };
  await publishAreaFiles(options, io);
  assert.equal(controller.signal.aborted, true);
  for (const file of options.files) assert.equal(await fs.readFile(path.join(options.repoDir, file.path), 'utf8'), 'worker');
  const manifest = JSON.parse(await fs.readFile(path.join(options.runDir, 'publication/manifest.json')));
  assert.equal(manifest.status, 'committed');
  assert.deepEqual(manifest.files.map(row => row.status), ['published', 'published']);
});

test('save between displacement and publication is never overwritten', async t => {
  const options = await fixture(t);
  const io = { ...fs, async rename(...args) {
    await fs.rename(...args);
    await fs.writeFile(args[0], 'new concurrent file');
  } };
  await assert.rejects(publishAreaFiles(options, io), { code: 'EEXIST' });
  assert.equal(await fs.readFile(path.join(options.repoDir, 'map.md'), 'utf8'), 'new concurrent file');
  assert.equal(await fs.readFile(path.join(options.runDir, 'publication/0'), 'utf8'), 'original');
});

test('rejected untracked output and ignored scratch evidence survive worker cleanup', async t => {
  const options = await fixture(t);
  await fs.writeFile(path.join(options.repoDir, '.gitignore'), '.ticketry-dev/\n');
  const git = args => execFileSync('git', args, { cwd: options.repoDir, stdio: 'pipe' });
  git(['init']); git(['add', '.']);
  git(['-c', 'user.name=Fixture', '-c', 'user.email=fixture@localhost', 'commit', '-m', 'baseline']);
  const area = { id: 'fixture', writeSet: ['map.md', 'new-suite.mjs'], scratchDir: '.ticketry-dev/fixture' };
  const worker = await createAreaWorkspace({ ...options, area });
  await fs.writeFile(path.join(worker.repoDir, 'new-suite.mjs'), 'new suite bytes');
  await fs.writeFile(path.join(worker.repoDir, 'suite.mjs'), 'unauthorized write');
  await fs.writeFile(path.join(worker.repoDir, area.scratchDir, 'notes.txt'), 'scratch notes');
  const observed = await worker.publish();
  assert.ok(observed.violations.some(row => row.path === 'suite.mjs'));
  await worker.close();
  assert.equal(await fs.readFile(path.join(options.runDir, 'worker-output/new-suite.mjs'), 'utf8'), 'new suite bytes');
  assert.equal(await fs.readFile(path.join(options.runDir, 'worker-scratch/notes.txt'), 'utf8'), 'scratch notes');
  await assert.rejects(fs.stat(path.join(options.repoDir, 'new-suite.mjs')), { code: 'ENOENT' });
});

 test('cancellation before publish still archives unpublished additions on close', async t => {
  const options = await fixture(t);
  const git = args => execFileSync('git', args, { cwd: options.repoDir, stdio: 'pipe' });
  git(['init']); git(['add', '.']);
  git(['-c', 'user.name=Fixture', '-c', 'user.email=fixture@localhost', 'commit', '-m', 'baseline']);
  const area = { id: 'cancel', writeSet: ['new-suite.mjs'], scratchDir: '.ticketry-dev/cancel' };
  const worker = await createAreaWorkspace({ ...options, area });
  await fs.writeFile(path.join(worker.repoDir, 'new-suite.mjs'), 'cancelled suite');
  const controller = new AbortController(); controller.abort();
  await assert.rejects(worker.publish({ signal: controller.signal }), { name: 'AbortError' });
  await worker.close();
  assert.equal(await fs.readFile(path.join(options.runDir, 'worker-output/new-suite.mjs'), 'utf8'), 'cancelled suite');
});
