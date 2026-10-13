import { mkdir, writeFile } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { createWebStackPool } from './web-stack-pool.mjs';
import { createDesktopSlot } from './desktop-slot.mjs';
import { runCodex } from './codex-runner.mjs';

// Explicit paid smoke probe; never part of the fake-executable test suite.
const repoDir = process.cwd();
const runDir = path.join(repoDir, '.ticketry-dev/e2e-verify', `live-${Date.now()}`);
await mkdir(runDir, { recursive: true });
const schema = { type: 'object', properties: {
  surface: { type: 'string', enum: ['web', 'desktop'] },
  text: { type: 'string', minLength: 1 },
  accessed: { type: 'boolean' },
  blocker: { type: 'string' },
}, required: ['surface', 'text', 'accessed', 'blocker'], additionalProperties: false };
const surface = process.argv[2] ?? 'web';
if (!['web', 'desktop'].includes(surface)) throw new Error('Expected web or desktop');
const owner = surface === 'web' ? createWebStackPool({ repoDir }) : createDesktopSlot({ repoDir });
const summary = { surface, runDir };
let browserServer;
const stopBrowser = () => { void browserServer?.close().catch(error => {
  summary.browserCleanupError = error.message;
}); };
process.once('SIGINT', stopBrowser);
process.once('SIGTERM', stopBrowser);
try {
  const stack = await owner.acquire();
  if (stack.status === 'unavailable') Object.assign(summary, stack);
  else {
    summary.endpoint = surface === 'web' ? stack.url : `http://127.0.0.1:${stack.port}`;
    summary.temporaryDir = stack.temporaryDir ?? stack.root;
    const externalBrowser = surface === 'web' && process.argv.includes('--external-browser');
    if (externalBrowser) {
      const require = createRequire(path.join(repoDir, 'studio/package.json'));
      browserServer = await require('@playwright/test').chromium.launchServer({ host: '127.0.0.1' });
      summary.browserEndpoint = browserServer.wsEndpoint();
    }
    const driver = surface === 'web'
      ? `Use the installed @playwright/test Chromium driver ${externalBrowser ? `with chromium.connect(${JSON.stringify(summary.browserEndpoint)})` : 'with chromium.launch()'} to open ${stack.url} and read one visible element, such as the Capture an idea textbox placeholder. Close Chromium afterwards.`
      : `Use the installed webdriverio remote driver to connect to hostname 127.0.0.1 port ${stack.port}, capabilities {"wdio:tauriServiceOptions":{"windowLabel":"main"}}. Read one visible element. Delete the WebDriver session afterwards.`;
    const prompt = `This is a scoped live infrastructure probe. ${driver} Use node scripts in your scratch directory ${path.join(runDir, surface)} with createRequire(${JSON.stringify(path.join(repoDir, 'studio/package.json'))}) to load dependencies. Do not edit repository files or use other app endpoints. Do not launch child agents or update work items. Return surface=${surface}, text equal to the visible text or placeholder you actually read, accessed=true and blocker="" on success. If execution is denied, return accessed=false, text="unavailable", and the exact error in blocker. Do not request a sandbox bypass.`;
    const result = await runCodex({ repoDir, runDir: path.join(runDir, surface), prompt, schema,
      stackDirs: [summary.temporaryDir], timeoutMs: 180_000 });
    Object.assign(summary, result);
    await stack.release();
  }
} catch (error) { Object.assign(summary, { status: 'unavailable', reason: error.stack }); }
finally {
  try { await browserServer?.close(); } finally { await owner.close(); }
  process.removeListener('SIGINT', stopBrowser);
  process.removeListener('SIGTERM', stopBrowser);
}
if (summary.temporaryDir) summary.directoryRemoved = !existsSync(summary.temporaryDir);
await writeFile(path.join(runDir, 'summary.json'), JSON.stringify(summary, null, 2));
console.log(JSON.stringify(summary, null, 2));
process.exitCode ??= summary.status === 'complete' && summary.result?.accessed ? 0 : 1;
