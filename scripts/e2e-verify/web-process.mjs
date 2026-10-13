import { spawn } from 'node:child_process';
import { setTimeout as delay } from 'node:timers/promises';
import { captureProcessTree, signalProcessTree, waitProcessTree } from './process-tree.mjs';

export function startCommand(command, { cwd, env, log } = {}) {
  const child = spawn(command[0], command.slice(1), { cwd, env, detached: true, stdio: ['ignore', 'pipe', 'pipe'] });
  child.stdout.on('data', chunk => log?.write(chunk));
  child.stderr.on('data', chunk => log?.write(chunk));
  // Store spawn failures so callers can report them without an unhandled event.
  child.on('error', error => { child.launchError = error; });
  return child;
}

export async function stopCommand(child) {
  if (!child?.pid) return;
  // Snapshot before TERM: a detached browser may otherwise become orphaned.
  const tree = await captureProcessTree(child.pid);
  signalProcessTree(tree, 'SIGTERM');
  await delay(100);
  signalProcessTree(tree, 'SIGKILL');
  await waitProcessTree(tree);
  if (child.exitCode === null && child.signalCode === null) await new Promise(resolve => child.once('exit', resolve));
}

export async function runCommand(command, options) {
  options.signal?.throwIfAborted();
  const child = startCommand(command, options);
  let stopping;
  const abort = () => { stopping ??= stopCommand(child); };
  options.signal?.addEventListener('abort', abort, {once:true});
  let result;
  try {
    result = await new Promise((resolve, reject) => {
      child.once('error', reject);
      child.once('exit', (code) => resolve(code));
    });
  } finally {
    options.signal?.removeEventListener('abort', abort);
    await stopping;
  }
  options.signal?.throwIfAborted();
  if (result !== 0) throw new Error(`${command.join(' ')} exited ${result}`);
}

export async function waitForWeb(url, child, timeoutMs, signal) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    signal?.throwIfAborted();
    if (child.launchError) throw child.launchError;
    if (child.exitCode !== null || child.signalCode !== null) throw new Error(`Web stack exited before readiness (${child.exitCode ?? child.signalCode})`);
    try { if ((await fetch(url, {signal: signal ? AbortSignal.any([signal, AbortSignal.timeout(1000)]) : AbortSignal.timeout(1000)})).ok) return; } catch {}
    signal?.throwIfAborted();
    try { await delay(100, undefined, { signal }); }
    catch (error) { signal?.throwIfAborted(); throw error; }
  }
  throw new Error(`Web stack startup timed out after ${timeoutMs}ms`);
}
