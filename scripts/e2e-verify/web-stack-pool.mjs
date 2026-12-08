import { spawnSync } from 'node:child_process';
import { createWriteStream, existsSync } from 'node:fs';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { buildWebHookRunnerCommand } from '../web-dev.mjs';
import { productIdentity } from '../product-identity.mjs';
import { loadWebDevDefaults } from '../web-dev-defaults.mjs';
import { selectAvailablePort } from './ports.mjs';
import { completeWebOnboarding } from './web-onboarding.mjs';
import { runCommand, startCommand, stopCommand, waitForWeb } from './web-process.mjs';
import { resolveEditionBuild } from '../../studio/scripts/edition-build-policy.mjs';

/** Own disposable web stacks; every acquired lease must be released or pool closed. */
export function createWebStackPool({ repoDir, temporaryRoot = tmpdir(), environment = process.env,
  signal, startupTimeoutMs = 180_000, lifetimeMs, stackCommand, warmUpCommands,
  onboard = completeWebOnboarding } = {}) {
  if (!repoDir) throw new Error('repoDir is required');
  const editionBuild = resolveEditionBuild(environment);
  environment = editionBuild.environment;
  const leases = new Set();
  const pending = new Set();
  const controller = new AbortController();
  let warming, closing, closed = false;
  const hook = buildWebHookRunnerCommand({ cwd: repoDir });
  const commands = warmUpCommands ?? [[hook.command, ...hook.args], ['cargo', 'build', '--locked',
    '--manifest-path', path.join(repoDir, 'studio/src-tauri/Cargo.toml'), '-p', 'ticketry-dev-tools', '--bin', 'ticketry_graphql_adapter',
    ...(editionBuild.cargoFeatures.length ? ['--features', editionBuild.cargoFeatures.join(',')] : [])]];
  function warmUp() {
    controller.signal.throwIfAborted();
    return warming ??= (async () => {
      for (const command of commands) await runCommand(command, { cwd: repoDir, env: environment, signal: controller.signal, log: process.stdout });
    })();
  }
  function close() {
    return closing ??= (async () => {
      closed = true;
      controller.abort(signal?.reason ?? new Error('Web stack pool is closed'));
      await Promise.allSettled([warming, ...pending]);
      await Promise.all([...leases].map(lease => lease.release()));
      process.removeListener('SIGINT', onInterrupt);
      process.removeListener('SIGTERM', onTerminate);
      signal?.removeEventListener('abort', onAbort);
    })();
  }
  const onInterrupt = () => { process.exitCode = 130; void close(); };
  const onTerminate = () => { process.exitCode = 143; void close(); };
  const onAbort = () => { void close().catch(() => {}); };
  signal?.addEventListener('abort', onAbort, { once: true });
  if (signal?.aborted) { closed = true; controller.abort(signal.reason); }
  if (!signal) {
    process.once('SIGINT', onInterrupt);
    process.once('SIGTERM', onTerminate);
  }
  function acquire() {
    const promise = startStack();
    pending.add(promise);
    promise.then(() => pending.delete(promise), () => pending.delete(promise));
    return promise;
  }
  async function startStack() {
    controller.signal.throwIfAborted();
    if (closed) throw new Error('Web stack pool is closed');
    await warmUp();
    controller.signal.throwIfAborted();
    const temporaryDir = await mkdtemp(path.join(temporaryRoot, 'ticketry-web-stack-'));
    const dataDir = path.join(temporaryDir, 'data');
    const tmuxSocket = `ticketry-e2e-${path.basename(temporaryDir)}`;
    const stackController = new AbortController();
    let child, log, tmux, env, timer, releasing, onboarding;
    const lease = { dataDir, temporaryDir,
      release: () => releasing ??= (async () => {
        stackController.abort(new Error('Web stack lease released'));
        clearTimeout(timer);
        await stopCommand(child);
        await Promise.allSettled([onboarding]);
        if (tmux) spawnSync(tmux, ['-L', tmuxSocket, 'kill-server'], { env, stdio: 'ignore' });
        log?.end();
        await rm(temporaryDir, { recursive: true, force: true });
        leases.delete(lease);
      })(),
    };
    leases.add(lease);
    const abort = () => { void lease.release().catch(() => {}); };
    controller.signal.addEventListener('abort', abort, { once: true });
    try {
      controller.signal.throwIfAborted();
      const bin = path.join(temporaryDir, 'bin');
      await mkdir(dataDir); await mkdir(bin);
      const frontendPort = await selectAvailablePort();
      const adapterPort = await selectAvailablePort({ excludedPorts: [frontendPort] });
      const codex = path.join(bin, 'codex');
      const quote = value => "'" + value.replaceAll("'", "'\"'\"'") + "'";
      await writeFile(codex, `#!/bin/sh\nexec ${quote(process.execPath)} ${quote(path.join(repoDir, 'studio/scripts/desktop-acceptance-provider.mjs'))} ${quote(temporaryDir)} "$@"\n`, { mode: 0o755 });
      tmux = environment.TICKETRY_DESKTOP_ACCEPTANCE_TMUX ?? ['/opt/homebrew/bin/tmux', '/usr/local/bin/tmux', '/usr/bin/tmux',
        ...String(environment.PATH ?? '').split(path.delimiter).map(dir => path.join(dir, 'tmux'))].find(existsSync);
      if (!tmux) throw new Error('tmux is required for disposable stacks');
      await writeFile(path.join(dataDir, 'approved-executables.json'), JSON.stringify({ tools: [{ tool: 'codex', path: codex }, { tool: 'tmux', path: tmux }] }));
      env = { ...environment, ...Object.fromEntries(productIdentity.dataDirectoryPathEnvironmentVariables.map(name => [name, dataDir])), MUXED_FORCE_SQLITE: 'true',
        MUXED_DATA_DIR: dataDir, MUXED_TMUX_SOCKET: tmuxSocket, MUXED_FRONTEND_PORT: String(frontendPort),
        TICKETRY_GRAPHQL_ADAPTER_PORT: String(adapterPort), MUXED_DEVELOPMENT_LOG_PATH: path.join(temporaryDir, 'development.log'), CODEX_HOME: path.join(temporaryDir, 'codex-settings'),
        // The chat host stays Off in disposable stacks, whatever the shell opted into.
        TICKETRY_ADAPTER_CHAT_HOST: '0' };
      const defaults = loadWebDevDefaults({ configPath: path.join(repoDir, '.ticketry-dev/web-defaults.json'), environment: env });
      const isolationSettings = ['TICKETRY_EDITION', 'MUXED_DATA_DIR', 'MUXED_TMUX_SOCKET', 'MUXED_FRONTEND_PORT', 'TICKETRY_GRAPHQL_ADAPTER_PORT'];
      if (defaults.reuseGraphqlAdapter || isolationSettings.some(name => defaults.environment[name] !== env[name])) {
        throw new Error('Shared web defaults override disposable stack isolation');
      }
      controller.signal.throwIfAborted();
      log = createWriteStream(path.join(temporaryDir, 'web-stack.log'));
      child = startCommand(stackCommand ?? [process.execPath, path.join(repoDir, 'scripts/web-dev.mjs')], { cwd: repoDir, env, log });
      Object.assign(lease, { url: `http://127.0.0.1:${frontendPort}`, adapterUrl: `http://127.0.0.1:${adapterPort}`, frontendPort, adapterPort });
      child.once('exit', () => { void lease.release(); });
      if (lifetimeMs !== undefined) timer = setTimeout(() => { void lease.release(); }, lifetimeMs);
      await waitForWeb(lease.url, child, startupTimeoutMs, controller.signal);
      stackController.signal.throwIfAborted();
      onboarding = onboard(lease, { repoDir, signal: stackController.signal, environment: env });
      await onboarding;
      controller.signal.throwIfAborted();
      stackController.signal.throwIfAborted();
      return lease;
    } catch (error) { await lease.release(); throw error; }
    finally { controller.signal.removeEventListener('abort', abort); }
  }
  return { warmUp, acquire, close };
}
