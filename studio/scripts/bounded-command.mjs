import { spawn } from "node:child_process";
import { availableParallelism } from "node:os";

const limit = Math.max(2, Math.min(6, availableParallelism()));
let running = 0;
const waiting = [];

async function withSlot(work) {
  if (running >= limit) await new Promise((resolve) => waiting.push(resolve));
  else running += 1;
  try {
    return await work();
  } finally {
    // A waiter takes this slot over, so the count only drops without one.
    const next = waiting.shift();
    if (next) next();
    else running -= 1;
  }
}

/**
 * Runs a command to completion, at most a few at a time across all callers.
 * Rejects with the command's own output, as `describeFailure` renders it.
 */
export function runCommand(command, args, { describeFailure = (stdout) => stdout, ...options } = {}) {
  return withSlot(() => new Promise((resolve, reject) => {
    const child = spawn(command, args, { ...options, stdio: ["ignore", "pipe", "pipe"] });
    let stdout = "";
    let stderr = "";
    child.stdout.setEncoding("utf8").on("data", (chunk) => { stdout += chunk; });
    child.stderr.setEncoding("utf8").on("data", (chunk) => { stderr += chunk; });
    child.on("error", (error) => reject(new Error(`${command} could not start: ${error.message}`)));
    child.on("close", (code, signal) => {
      if (code === 0) resolve(stdout);
      else reject(new Error(
        `${command} ${args.join(" ")} failed (${signal ?? code})\n${describeFailure(stdout)}${stderr}`,
      ));
    });
  }));
}

/**
 * Waits for every task before reporting a failure, so a caller may delete the
 * directory they write to as soon as this settles.
 */
export async function allFinished(tasks) {
  const results = await Promise.allSettled(tasks);
  const failures = results.filter(({ status }) => status === "rejected").map(({ reason }) => reason);
  if (failures.length === 1) throw failures[0];
  if (failures.length > 1) {
    throw new AggregateError(failures, failures.map((failure) => failure.message ?? failure).join("\n"));
  }
  return results.map(({ value }) => value);
}
