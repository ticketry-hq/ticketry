import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';

function command(repoDir, name, args, remedy) {
  try { return execFileSync(name, args, { cwd: repoDir, encoding: 'utf8', timeout: 30_000, stdio: ['ignore', 'pipe', 'pipe'] }); }
  catch (error) { throw new Error(`Preflight: ${remedy}. ${error.stderr?.toString().trim() || error.message}`, { cause: error }); }
}

/** Execute the delivered map contracts through Bun's TypeScript loader. */
export async function checkContracts(repoDir) {
  const map = resolve(repoDir, 'docs/feature-map');
  for (const path of ['docs/feature-map/README.md', 'studio/src/test/feature-map/checkFeatureMap.ts', 'studio/src/test/feature-map/checkFeatureSuites.mjs']) {
    if (!existsSync(resolve(repoDir, path))) throw new Error(`Preflight: missing ${path}; deliver the feature-map interfaces before sweeping`);
  }
  const moduleUrl = name => JSON.stringify(pathToFileURL(resolve(repoDir, 'studio/src/test/feature-map', name)).href);
  const source = `import {checkFeatureMap} from ${moduleUrl('checkFeatureMap.ts')};\nimport {checkFeatureSuites} from ${moduleUrl('checkFeatureSuites.mjs')};\nconsole.log(JSON.stringify({mapViolations:checkFeatureMap(${JSON.stringify(map)},${JSON.stringify(repoDir)}),counterpartGaps:checkFeatureSuites(${JSON.stringify(map)},${JSON.stringify(resolve(repoDir, 'studio/e2e'))},${JSON.stringify(repoDir)})}));`;
  const output = command(repoDir, 'bun', ['--eval', source], 'I2/I4 checker import or execution failed; repair the delivered feature-map interfaces');
  let result;
  try { result = JSON.parse(output.trim()); } catch { throw new Error('Preflight: I2/I4 checker returned invalid JSON'); }
  if (!Array.isArray(result.mapViolations) || !Array.isArray(result.counterpartGaps)) throw new Error('Preflight: I2/I4 checker returned invalid findings');
  return result;
}

/** No paid execution occurs here; findings are baseline evidence, not blockers. */
export async function preflight({ repoDir }) {
  command(repoDir, 'git', ['rev-parse', '--show-toplevel'], 'run from a git checkout');
  command(repoDir, 'codex', ['login', 'status'], 'authenticate with codex login');
  command(repoDir, 'tmux', ['-V'], 'install tmux and put it on PATH');
  command(repoDir, 'bun', ['--version'], 'install Bun and put it on PATH');
  try {
    const require = createRequire(resolve(repoDir, 'studio/package.json'));
    const executable = require('playwright').chromium.executablePath();
    if (!existsSync(executable)) throw new Error(`missing ${executable}`);
  } catch (error) { throw new Error(`Preflight: install Playwright Chromium with bun --cwd studio x playwright install chromium (${error.message})`); }
  return checkContracts(repoDir);
}
