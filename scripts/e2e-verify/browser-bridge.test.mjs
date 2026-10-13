import test from 'node:test';
import assert from 'node:assert/strict';
import { createBrowserBridge } from './browser-bridge.mjs';

test('browser bridge launches a fresh loopback browser and releases its server once', async () => {
  let launches = 0, closes = 0;
  const chromium = { async launchServer(options) {
    launches++;
    assert.equal(options.host, '127.0.0.1');
    assert.equal(options.port, 0);
    assert.equal(options.headless, true);
    return { wsEndpoint: () => 'ws://127.0.0.1:40111/private-browser', close: async () => { closes++; } };
  } };
  const bridge = await createBrowserBridge({ repoDir: '/fixture', chromium });
  assert.equal(bridge.browserEndpoint, 'ws://127.0.0.1:40111/private-browser');
  await bridge.release(); await bridge.release();
  assert.equal(launches, 1); assert.equal(closes, 1);
});

test('cancellation during browser startup awaits launch then closes before rejecting', async () => {
  const controller = new AbortController();let launched, resolveLaunch, closed=false;
  const started=new Promise(resolve=>launched=resolve);
  const chromium={launchServer:()=>{launched();return new Promise(resolve=>resolveLaunch=resolve);}};
  const pending=createBrowserBridge({repoDir:'/fixture',chromium,signal:controller.signal});
  const rejected=assert.rejects(pending,/sweep cancelled/);
  await started;controller.abort(new Error('sweep cancelled'));
  resolveLaunch({wsEndpoint:()=>'',close:async()=>{closed=true;}});
  await rejected;assert.equal(closed,true);
});
