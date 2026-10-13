import { createRequire } from 'node:module';
import { resolve } from 'node:path';

/** A fresh loopback browser lets sandboxed agents connect without launching a host process. */
export async function createBrowserBridge({ repoDir, chromium, signal } = {}) {
  signal?.throwIfAborted();
  if (!chromium) {
    const require = createRequire(resolve(repoDir, 'studio/package.json'));
    chromium = require('playwright').chromium;
  }
  const server = await chromium.launchServer({ host: '127.0.0.1', port: 0, headless: true });
  let releasing;
  const release = () => releasing ??= (async () => {
    signal?.removeEventListener('abort', abort);
    await server.close();
  })();
  const abort = () => { void release().catch(() => {}); };
  signal?.addEventListener('abort', abort, { once: true });
  if (signal?.aborted) {
    await release();
    signal.throwIfAborted();
  }
  return { browserEndpoint: server.wsEndpoint(), release };
}
