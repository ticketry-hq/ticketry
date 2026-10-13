import { execFile, spawnSync } from 'node:child_process';
import { promisify } from 'node:util';
import { setTimeout as delay } from 'node:timers/promises';

const execute = promisify(execFile);

async function processTable() {
  const { stdout } = await execute('ps', ['-A', '-o', 'pid=,ppid=,pgid=,stat='], { maxBuffer: 16 * 1024 * 1024 });
  return stdout.trim().split('\n').map(line => {
    const [pid, parent, group, state] = line.trim().split(/\s+/);
    return { pid: Number(pid), parent: Number(parent), group: Number(group), state };
  });
}

/** Capture ancestry before stopping the leader, which would reparent its children. */
export async function captureProcessTree(rootPid) {
  if (!Number.isInteger(rootPid) || rootPid <= 0) throw new Error('A positive process ID is required');
  if (process.platform === 'win32') return { rootPid, pids: [rootPid], groups: [] };
  const rows = await processTable();
  // A detached leader may have exited before its exit handler starts cleanup.
  // Its remaining process group still identifies inherited descendants.
  const pids = [...new Set([rootPid, ...rows.filter(row => row.group === rootPid).map(row => row.pid)])];
  const owned = new Set(pids);
  for (let index = 0; index < pids.length; index++) {
    for (const row of rows) {
      if (row.parent === pids[index] && !owned.has(row.pid)) {
        pids.push(row.pid);
        owned.add(row.pid);
      }
    }
  }
  // Signal only groups whose leader belongs to this subtree; never the caller's group.
  const groups = [...new Set(rows.filter(row => owned.has(row.pid) && owned.has(row.group)).map(row => row.group))];
  return { rootPid, pids, groups };
}

/** Reuse a captured tree for escalation, including descendants that detached. */
export function signalProcessTree({ rootPid, pids, groups }, signal) {
  if (process.platform === 'win32') {
    const result = spawnSync('taskkill', ['/pid', String(rootPid), '/T', '/F'], { stdio: 'ignore' });
    if (result.error) throw result.error;
    return;
  }
  let failure;
  const send = (pid, group = false) => {
    try { process.kill(pid, signal); }
    catch (error) {
      // macOS can report EPERM for an exited group. Captured PIDs are also
      // signalled directly, and waitProcessTree verifies group completion.
      if (error.code !== 'ESRCH' && !(group && error.code === 'EPERM')) failure ??= error;
    }
  };
  for (const group of groups) send(-group, true);
  for (const pid of [...pids].reverse()) send(pid);
  if (failure) throw failure;
}

/** Wait for scoped processes to exit; unreaped zombies cannot execute or own ports. */
export async function waitProcessTree({ pids, groups }, { timeoutMs = 5000 } = {}) {
  const deadline = Date.now() + timeoutMs;
  const owned = new Set(pids);
  const ownedGroups = new Set(groups);
  do {
    const live = process.platform === 'win32'
      ? pids.some(pid => { try { process.kill(pid, 0); return true; } catch (error) { return error.code !== 'ESRCH'; } })
      : (await processTable()).some(row => (owned.has(row.pid) || ownedGroups.has(row.group)) && !row.state?.startsWith('Z'));
    if (!live) return;
    await delay(20);
  } while (Date.now() < deadline);
  throw new Error('Process tree did not terminate');
}
