import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtemp, mkdir, writeFile, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { computeChangeSignal } from './change-signal.mjs';

test('change signal includes committed drift and staged, unstaged and new relevant paths', async t => {
  const repo = await mkdtemp(join(tmpdir(), 'sweep-signal-'));
  t.after(() => rm(repo, { recursive: true, force: true }));
  const git = (...args) => execFileSync('git', args, { cwd: repo, encoding: 'utf8' }).trim();
  git('init', '-q'); git('config', 'user.name', 'Fixture'); git('config', 'user.email', 'fixture@example.com');
  await mkdir(join(repo, 'product'));
  await writeFile(join(repo, 'entry.md'), '# Map'); await writeFile(join(repo, 'product/code.txt'), 'old');
  git('add', '.'); git('commit', '-qm', 'map baseline');
  const entryLastCommit = git('rev-parse', 'HEAD');
  await writeFile(join(repo, 'product/code.txt'), 'committed'); git('add', '.'); git('commit', '-qm', 'product changes');
  await writeFile(join(repo, 'product/staged.txt'), 'staged'); git('add', 'product/staged.txt');
  await writeFile(join(repo, 'product/code.txt'), 'dirty'); await writeFile(join(repo, 'product/new.txt'), 'new');
  await writeFile(join(repo, 'unrelated.txt'), 'other');
  const signal = await computeChangeSignal(repo, { entryPath: 'entry.md', relevantCode: ['product'] });
  assert.equal(signal.entryLastCommit, entryLastCommit);
  assert.deepEqual(signal.changedSinceEntryCommit, ['product/code.txt', 'product/staged.txt']);
  assert.deepEqual(signal.uncommittedChanges, ['product/code.txt', 'product/new.txt', 'product/staged.txt']);
});

test('an uncommitted entry has no last-commit comparison and literal paths retain spaces', async t => {
  const repo = await mkdtemp(join(tmpdir(), 'sweep-signal-new-'));
  t.after(() => rm(repo, { recursive: true, force: true }));
  execFileSync('git', ['init', '-q'], { cwd: repo });
  await mkdir(join(repo, 'product code'));
  await writeFile(join(repo, 'entry.md'), '# New map');
  await writeFile(join(repo, 'product code/new file.txt'), 'new');
  const signal = await computeChangeSignal(repo, { entryPath: 'entry.md', relevantCode: ['product code'] });
  assert.deepEqual(signal, { entryLastCommit: null, changedSinceEntryCommit: [], uncommittedChanges: ['product code/new file.txt'] });
});
