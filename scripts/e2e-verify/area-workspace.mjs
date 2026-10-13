import path from 'node:path';
import { tmpdir } from 'node:os';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { mkdtemp, mkdir, copyFile, symlink, readlink, lstat, rm, writeFile, realpath, cp } from 'node:fs/promises';
import { checkoutState } from './checkout-state.mjs';
import { snapshotCheckout, checkCheckout } from './checkout-guard.mjs';
import { assertSourceContained } from './checkout-paths.mjs';
import { publishAreaFiles } from './area-publication.mjs';
import { runCodex } from './codex-runner.mjs';

const execute = promisify(execFile);
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const inside = (root, candidate) => candidate === root || candidate.startsWith(root + path.sep);

/** Give each worker its own checkout; only validated owned changes reach the source. */
export async function createAreaWorkspace({ repoDir, runDir, area, signal }) {
  signal?.throwIfAborted();
  repoDir = await realpath(repoDir);
  const root = await realpath(await mkdtemp(path.join(tmpdir(), 'ticketry-area-')));
  const workspace = path.join(root, 'checkout');
  await mkdir(workspace);
  const git = args => execute('git', ['-C', workspace, ...args], { maxBuffer: 64 * 1024 * 1024 });
  try {
    const original = await checkoutState(repoDir);
    for (const [name, file] of Object.entries(original.files)) {
      signal?.throwIfAborted();
      const source = path.join(repoDir, name), target = path.join(workspace, name);
      await assertSourceContained(repoDir, name);
      await mkdir(path.dirname(target), { recursive: true });
      if (file.kind === 'symlink') await symlink(await readlink(source), target);
      else if (file.kind === 'file') await copyFile(source, target);
      else throw new Error(`Unsupported worker checkout path: ${name}`);
    }
    await git(['init', '--quiet']);
    await writeFile(path.join(workspace, '.git/info/exclude'), '/node_modules\n/studio/node_modules\n');
    await git(['add', '--force', '.']);
    await git(['-c', 'user.name=Ticketry sweep', '-c', 'user.email=sweep@localhost', '-c', 'core.hooksPath=/dev/null', 'commit', '--quiet', '--no-gpg-sign', '--allow-empty', '-m', 'Worker baseline']);
    const snapshot = await snapshotCheckout({ repoDir: workspace, runDir: path.join(root, 'guard'), writeSets: area.writeSet });
    // Copying must not silently absorb an edit that raced the source snapshot.
    if (!same(original.files, snapshot.files)) throw new Error('Checkout changed while preparing worker isolation');
    snapshot.dirtyPaths = original.dirtyPaths;
    // Existing dependencies are readable through links, never granted writable roots.
    for (const name of ['node_modules', 'studio/node_modules']) {
      try {
        await lstat(path.join(repoDir, name));
        await mkdir(path.dirname(path.join(workspace, name)), { recursive: true });
        await symlink(path.join(repoDir, name), path.join(workspace, name));
      } catch (error) { if (!['ENOENT', 'EEXIST'].includes(error.code)) throw error; }
    }
    await mkdir(path.join(workspace, area.scratchDir), { recursive: true });
    async function archiveOutputs(observed, edited) {
      const outputs = path.join(runDir, 'worker-output');
      await mkdir(outputs, { recursive: true });
      for (const file of observed.changedFiles) {
        if (edited.files[file.path]?.kind !== 'file') continue;
        const destination = path.join(outputs, file.path);
        await mkdir(path.dirname(destination), { recursive: true });
        await copyFile(path.join(workspace, file.path), destination);
      }
      return outputs;
    }
    return {
      repoDir: workspace,
      async run(options) {
        // A stack root containing the source would undo worker isolation.
        const stackDirs = [];
        for (const dir of options.stackDirs ?? []) {
          const canonical = await realpath(dir);
          if (!inside(canonical, repoDir) && !inside(repoDir, canonical)) stackDirs.push(canonical);
        }
        const temporaryDir = path.join(workspace, area.scratchDir, 'tmp');
        await mkdir(temporaryDir, { recursive: true });
        return runCodex({ ...options, repoDir: workspace, exclusiveWorkspace: true,
          env: { ...options.env, TMPDIR: temporaryDir, TMP: temporaryDir, TEMP: temporaryDir },
          scratchDirs: [path.join(workspace, area.scratchDir)], stackDirs });
      },
      async publish({ signal } = {}) {
        signal?.throwIfAborted();
        const observed = await checkCheckout(snapshot);
        const current = await checkoutState(repoDir);
        const edited = await checkoutState(workspace);
        for (const file of observed.changedFiles) {
          if (!same(original.files[file.path], current.files[file.path])) {
            observed.violations.push({ kind: 'publish-conflict', path: file.path, message: 'Source changed after worker snapshot; refusing to overwrite concurrent edits' });
          }
          if (file.change !== 'deleted' && edited.files[file.path]?.kind !== 'file') {
            observed.violations.push({ kind: 'unsafe-output', path: file.path, message: 'Worker output must be a regular file' });
          }
        }
        // Validate destination ancestors before importing any file.
        for (const file of observed.changedFiles) {
          for (let parent = path.dirname(file.path); parent !== '.'; parent = path.dirname(parent)) {
            try {
              const stat = await lstat(path.join(repoDir, parent));
              if (!stat.isDirectory() || stat.isSymbolicLink()) throw new Error(`Unsafe worker destination: ${file.path}`);
            } catch (error) { if (error.code !== 'ENOENT') throw error; }
          }
        }
        const attributed = { ...observed,
          fatal: observed.fatal.map(row => ({ ...row, areaId: area.id })),
          violations: observed.violations.map(row => ({ ...row, areaId: area.id })) };
        await writeFile(path.join(runDir, 'worker-guard.json'), JSON.stringify(attributed, null, 2));
        const { stdout } = await git(['diff', '--binary', '--no-ext-diff', '--no-textconv', snapshot.head]);
        await writeFile(path.join(runDir, 'worker.patch'), stdout);
        // Keep additions and rejected output too: git diff omits untracked files.
        const outputs = await archiveOutputs(observed, edited);
        if (!observed.fatal.length && !observed.violations.length) {
          await publishAreaFiles({ repoDir, runDir, outputs, files: observed.changedFiles,
            original: original.files, signal });
        }
        return attributed;
      },
      async close() {
        // Cancellation may have skipped publish; retain all output before cleanup.
        await archiveOutputs(await checkCheckout(snapshot), await checkoutState(workspace));
        // Retain screenshots, notes and cancellation evidence before removing isolation.
        try {
          await cp(path.join(workspace, area.scratchDir), path.join(runDir, 'worker-scratch'),
            { recursive: true, dereference: false });
        } catch (error) { if (error.code !== 'ENOENT') throw error; }
        await rm(root, { recursive: true, force: true });
      },
    };
  } catch (error) {
    await rm(root, { recursive: true, force: true });
    throw error;
  }
}
