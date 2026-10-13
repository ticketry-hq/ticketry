import assert from 'node:assert/strict';
import test from 'node:test';
import net from 'node:net';
import { selectAvailablePort } from './ports.mjs';

test('disposable stacks choose available ports outside product and browser defaults', async () => {
  const ports = await Promise.all(Array.from({ length: 30 }, () => selectAvailablePort()));
  for (const port of ports) {
    assert.ok(![5174, 4173, 18787].includes(port));
    const server = net.createServer();
    await new Promise((resolve, reject) => server.once('error', reject).listen(port, '127.0.0.1', resolve));
    await new Promise((resolve) => server.close(resolve));
  }
});
