import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { validateWriteSets } from './checkout-paths.mjs';

const execute = promisify(execFile);
const names = output => output.split('\0').filter(Boolean);
const unique = paths => [...new Set(paths)].sort();

export async function computeChangeSignal(repoDir, area) {
  validateWriteSets([area.entryPath, ...area.relevantCode]);
  const git = async args => (await execute('git', ['--literal-pathspecs', ...args], { cwd: repoDir, encoding: 'utf8', maxBuffer: 16 * 1024 * 1024 })).stdout;
  const hasHead = await git(['rev-parse', '--verify', '--quiet', 'HEAD']).then(() => true, error => {
    if (error.code === 1) return false;
    throw error;
  });
  const entryLastCommit = hasHead ? (await git(['log', '-1', '--format=%H', '--', area.entryPath])).trim() || null : null;
  if (!area.relevantCode.length) return { entryLastCommit, changedSinceEntryCommit: [], uncommittedChanges: [] };
  const paths = ['--', ...area.relevantCode];
  const [changed, unstaged, staged, untracked] = await Promise.all([
    entryLastCommit ? git(['diff', '--name-only', '-z', entryLastCommit, ...paths]) : Promise.resolve(''),
    git(['diff', '--name-only', '-z', ...paths]),
    git(['diff', '--cached', '--name-only', '-z', ...paths]),
    git(['ls-files', '--others', '--exclude-standard', '-z', ...paths]),
  ]);
  return { entryLastCommit, changedSinceEntryCommit: unique(names(changed)), uncommittedChanges: unique([...names(unstaged), ...names(staged), ...names(untracked)]) };
}
