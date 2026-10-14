import path from 'node:path';
import { readdir } from 'node:fs/promises';
import { validateWriteSets } from './checkout-paths.mjs';

export const sharedPaths = ['docs/feature-map/README.md', 'studio/src/test/feature-map/', 'studio/scripts/feature-e2e/', 'studio/e2e/support.ts', 'studio/e2e/support/', 'studio/e2e/helpers/', 'studio/e2e/fixtures/'];
const rootHelper = name => /^studio\/e2e\/[a-z0-9]+(?:-[a-z0-9]+)*-support\.ts$/.test(name);

/** Shared requests never authorize product files, package edits, or arbitrary E2E files. */
export function isSharedFile(name) {
  try { validateWriteSets([name]); } catch { return false; }
  return rootHelper(name) || sharedPaths.some(allowed => allowed.endsWith('/') ? name.startsWith(allowed) : name === allowed);
}

/** Discover potential existing helper writes before workers start, for original dirty backups. */
export async function discoverSharedHelpers(repoDir) {
  let entries;
  try { entries = await readdir(path.join(repoDir, 'studio/e2e'), { withFileTypes: true }); }
  catch (error) { if (error.code === 'ENOENT') return []; throw error; }
  return entries.filter(entry => entry.isFile() || entry.isSymbolicLink()).map(entry => `studio/e2e/${entry.name}`).filter(rootHelper).sort();
}
