import { createRequire } from 'node:module';
import { writeFile } from 'node:fs/promises';
import path from 'node:path';
import { runCommand } from './web-process.mjs';

/** Reuse the actual setup project, including generated catalog checks and UI tour. */
export async function completeWebOnboarding(stack, { repoDir, signal, environment = process.env }) {
  const require = createRequire(path.join(repoDir, 'studio/package.json'));
  const config = path.join(stack.temporaryDir, 'onboarding.config.mjs');
  await writeFile(config, `export default ${JSON.stringify({
    testDir: path.join(repoDir, 'studio/e2e'),
    testMatch: '**/onboarding.setup.ts',
    workers: 1,
    timeout: 60_000,
    expect: { timeout: 10_000 },
    reporter: [['list']],
    outputDir: path.join(stack.temporaryDir, 'onboarding-results'),
    use: { baseURL: stack.url },
  })};\n`);
  await runCommand([process.execPath, require.resolve('@playwright/test/cli'), 'test', '--config', config],
    { cwd: path.join(repoDir, 'studio'), env: environment, signal, log: process.stdout });
}
