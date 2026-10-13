import { spawnSync } from 'node:child_process';
import { rmSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildDesktopAcceptance, runDesktopBuildCommand } from '../../studio/scripts/desktop-acceptance-build.mjs';
import { spawnTicketry, stopProcess, waitForPort } from '../../studio/scripts/desktop-webdriver-session.mjs';
import { selectAvailablePort } from './ports.mjs';
import { createDesktopInstallation, findTmux } from './desktop-installation.mjs';

const studioRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../studio');
const targetDirectory = process.env.CARGO_TARGET_DIR ?? path.join(studioRoot, 'src-tauri/target');
async function build({ signal, environment } = {}) {
  await buildDesktopAcceptance({ signal, environment });
  await runDesktopBuildCommand('cargo', ['build', '--locked', '--manifest-path', path.join(studioRoot, 'src-tauri/Cargo.toml'),
    '-p', 'ticketry-hook', '--bin', 'ticketry-hook'], { signal, environment });
}

/** Warm one debug build, lease one isolated instance, release on timeout/signal/close. */
export function createDesktopSlot(options = {}) {
  const { platform = process.platform, build: buildApp = build, binary = path.join(targetDirectory, 'debug/ticketry'),
    hookBinary = path.join(targetDirectory, 'debug/ticketry-hook'), tmux = findTmux(), timeoutMs = 300_000, environment = process.env } = options;
  const buildController = new AbortController();
  let warm, active, closed = false, launching = false;
  const waiters = [];
  async function warmUp() {
    options.signal?.throwIfAborted();
    return warm ??= (async () => {
      if (platform !== 'darwin') return { status: 'unavailable', reason: `Desktop acceptance requires macOS (received ${platform})` };
      try { await buildApp({ signal: buildController.signal, environment }); return { status: 'available' }; }
      catch (error) { options.signal?.throwIfAborted(); return { status: 'unavailable', reason: `Desktop build failed: ${error.message}` }; }
    })();
  }
  function wake() { waiters.splice(0).forEach((resolve) => resolve()); }
  async function acquire() {
    const readiness = await warmUp();
    options.signal?.throwIfAborted();
    if (readiness.status === 'unavailable') return readiness;
    if (!tmux) return { status: 'unavailable', reason: 'tmux is unavailable' };
    while ((active || launching) && !closed) await new Promise((resolve) => waiters.push(resolve));
    options.signal?.throwIfAborted();
    if (closed) throw new Error('Desktop slot is closed');
    launching = true;
    let installation, child, cleanup, timer;
    const stdout = [], stderr = [];
    const startup = new AbortController();
    const release = () => cleanup ??= (async () => {
      startup.abort();
      clearTimeout(timer);
      await stopProcess(child);
      if (installation) {
        spawnSync(tmux, ['-L', 'ticketry-e2e', 'kill-server'], { env: { ...process.env, TMUX_TMPDIR: installation.tmuxDirectory }, stdio: 'ignore' });
        rmSync(installation.root, { recursive: true, force: true });
      }
      active = undefined;
      launching = false;
      wake();
    })();
    active = { release };
    try {
      installation = createDesktopInstallation({ ...options, binary, hookBinary, tmux });
      const port = await selectAvailablePort();
      options.signal?.throwIfAborted();
      if (closed) throw new Error('Desktop slot is closed');
      child = spawnTicketry(installation.binary, { ...environment, ...installation.environment, TAURI_WEBDRIVER_PORT: String(port) }, stdout, stderr);
      child.once('error', () => void release());
      child.once('exit', () => void release());
      timer = setTimeout(() => void release(), timeoutMs);
      timer.unref();
      await waitForPort(port, child, Math.min(timeoutMs, 90_000), startup.signal);
      if (cleanup) throw new Error('Desktop instance ended during startup');
      launching = false;
      return { status: 'ready', ...installation, port, webdriverUrl: `http://127.0.0.1:${port}`, child, stdout, stderr, release };
    } catch (error) { await release(); throw error; }
  }
  const signals = options.signalSource ?? process;
  const handleInterrupt = () => { if (signals === process) process.exitCode = 130; void close(); };
  const handleTermination = () => { if (signals === process) process.exitCode = 143; void close(); };
  const abort = () => { void close().catch(() => {}); };
  options.signal?.addEventListener('abort', abort, { once: true });
  if (options.signal?.aborted) { closed = true; buildController.abort(options.signal.reason); }
  if (!options.signal) {
    signals.on('SIGINT', handleInterrupt);
    signals.on('SIGTERM', handleTermination);
  }
  async function close() {
    closed = true;
    buildController.abort(options.signal?.reason);
    options.signal?.removeEventListener('abort', abort);
    signals.off('SIGINT', handleInterrupt);
    signals.off('SIGTERM', handleTermination);
    await active?.release();
    await Promise.allSettled([warm]);
    wake();
  }
  return { warmUp, acquire, close };
}
