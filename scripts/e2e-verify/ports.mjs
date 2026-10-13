import net from 'node:net';

/** Select a currently free loopback port, avoiding shipping/dev defaults. */
export async function selectAvailablePort({ excludedPorts = [] } = {}) {
  const reserved = new Set([5174, 4173, 18787, ...excludedPorts]);
  for (;;) {
    const port = await new Promise((resolve, reject) => {
      const server = net.createServer();
      server.once('error', reject);
      server.listen({ host: '127.0.0.1', port: 0 }, () => {
        const port = server.address().port;
        server.close((error) => error ? reject(error) : resolve(port));
      });
    });
    if (!reserved.has(port)) return port;
  }
}
