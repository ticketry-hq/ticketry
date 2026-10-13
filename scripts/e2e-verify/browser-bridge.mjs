import { createRequire } from 'node:module';
import { resolve } from 'node:path';

/** A fresh loopback browser lets sandboxed agents connect without launching a host process. */
export async function createBrowserBridge({ repoDir, chromium } = {}) {
  if (!chromium) {
    const require = createRequire(resolve(repoDir, 'studio/package.json'));
    chromium = require('playwright').chromium;
  }
  const server = await chromium.launchServer({ host: '127.0.0.1', port: 0, headless: true });
  let released = false;
  return {
    browserEndpoint: server.wsEndpoint(),
    async release() {
      if (released) return;
      released = true;
      await server.close();
    },
  };
}
