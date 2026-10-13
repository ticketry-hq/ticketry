import { spawn } from 'node:child_process';
import { mkdir, writeFile, readFile, rm } from 'node:fs/promises';
import { createWriteStream } from 'node:fs';
import { pipeline } from 'node:stream/promises';
import path from 'node:path';
import Ajv from 'ajv';
import { captureProcessTree, signalProcessTree, waitProcessTree } from './process-tree.mjs';

/** Run one Codex agent with a bounded lifetime and a JSON Schema result contract. */
export async function runCodex({ repoDir, runDir, prompt, schema, scratchDirs = [], stackDirs = [], timeoutMs = 300_000, model, reasoningEffort, env = {}, exclusiveWorkspace = false, signal }) {
  runDir = path.resolve(runDir);
  const schemaPath = path.join(runDir, 'output-schema.json');
  const resultPath = path.join(runDir, 'result.json');
  const eventsPath = path.join(runDir, 'events.jsonl');
  const stderrPath = path.join(runDir, 'stderr.log');
  const paths = { resultPath, eventsPath, stderrPath };
  const cancellationResult = cleanupError => ({
    status: 'incomplete', cancelled: true,
    reason: `Codex cancelled: ${signal.reason?.message ?? signal.reason ?? 'Run cancelled'}${cleanupError ? `; process-tree cleanup failed: ${cleanupError.message}` : ''}`,
    ...paths,
  });
  if (signal?.aborted) return cancellationResult();
  await mkdir(runDir, { recursive: true });
  const validate = new Ajv({ allErrors: true }).compile(schema);
  await writeFile(schemaPath, JSON.stringify(schema));
  await rm(resultPath, { force: true });
  const args = ['exec', '-C', path.resolve(repoDir), '--sandbox', 'workspace-write', '-c', 'sandbox_workspace_write.network_access=true', '--output-schema', schemaPath, '-o', resultPath, '--json'];
  if (exclusiveWorkspace) for (const setting of ['writable_roots=[]', 'exclude_tmpdir_env_var=true', 'exclude_slash_tmp=true']) args.push('-c', `sandbox_workspace_write.${setting}`);
  for (const dir of new Set([runDir, ...scratchDirs, ...stackDirs].map(dir => path.resolve(dir)))) args.push('--add-dir', dir);
  if (model) args.push('--model', model);
  if (reasoningEffort) args.push('-c', `model_reasoning_effort=${JSON.stringify(reasoningEffort)}`);
  args.push('-');
  if (signal?.aborted) return cancellationResult();
  const child = spawn('codex', args, { cwd: repoDir, env: { ...process.env, ...env }, detached: process.platform !== 'win32', stdio: ['pipe', 'pipe', 'pipe'] });
  const logs = Promise.allSettled([
    pipeline(child.stdout, createWriteStream(eventsPath)),
    pipeline(child.stderr, createWriteStream(stderrPath)),
  ]);
  child.stdin.on('error', () => {});
  child.stdin.end(prompt);
  let timedOut = false, cancelled = false;
  let termination, cleanupError;
  const terminate = () => {
    if (termination || !child.pid) return;
    termination = captureProcessTree(child.pid).then(async tree => {
      signalProcessTree(tree, 'SIGKILL');
      await waitProcessTree(tree);
    }).catch(error => {
      cleanupError = error;
      try { process.kill(-child.pid, 'SIGKILL'); } catch { child.kill('SIGKILL'); }
    });
  };
  const onAbort = () => {
    cancelled = true;
    terminate();
  };
  const timer = setTimeout(() => {
    timedOut = true;
    terminate();
  }, timeoutMs);
  signal?.addEventListener('abort', onAbort, { once: true });
  if (signal?.aborted) onAbort();
  const exit = await new Promise(resolve => {
    child.once('error', error => resolve({ error }));
    child.once('close', code => resolve({ code }));
  });
  clearTimeout(timer);
  signal?.removeEventListener('abort', onAbort);
  await termination;
  const logResults = await logs;
  if (cancelled) return cancellationResult(cleanupError);
  if (timedOut) return { status: 'incomplete', reason: `Codex timeout after ${timeoutMs}ms${cleanupError ? `; process-tree cleanup failed: ${cleanupError.message}` : ''}`, ...paths };
  if (exit.error || exit.code !== 0) return { status: 'incomplete', reason: exit.error?.message ?? `Codex exited with code ${exit.code}`, ...paths };
  const failedLog = logResults.find(result => result.status === 'rejected');
  if (failedLog) return { status: 'incomplete', reason: `Event capture failed: ${failedLog.reason.message}`, ...paths };
  try {
    const result = JSON.parse(await readFile(resultPath, 'utf8'));
    if (!validate(result)) return { status: 'incomplete', reason: `Invalid result: ${new Ajv().errorsText(validate.errors)}`, ...paths };
    return { status: 'complete', result, ...paths };
  } catch (error) {
    return { status: 'incomplete', reason: `Missing or unreadable result: ${error.message}`, ...paths };
  }
}
