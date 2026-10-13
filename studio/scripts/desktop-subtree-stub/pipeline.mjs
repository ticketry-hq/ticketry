import { spawnSync } from "node:child_process";
import { appendFileSync, mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { createInterface } from "node:readline";

import { monotonicNow } from "./run-records.mjs";

// Pipeline handoffs use the production terminal's stdin, including multiline
// Merge prompts. Queue immediately: completion can deliver the next prompt
// before its MCP response returns.
function promptQueue() {
  const prompts = [];
  let lines = [], wake;
  const input = createInterface({ input: process.stdin });
  input.on("line", (line) => {
    const clean = line.replace(/\x1b\[[0-9;]*m/g, "");
    if (/Merge step \(attempt \d+ of 3/.test(clean) || /Pipeline step \d+ of \d+:/.test(clean)) lines = [];
    lines.push(clean);
    if (clean.includes("Call complete_pipeline_step")) {
      prompts.push(lines.join("\n")); lines = [];
      wake?.(); wake = undefined;
    }
  });
  return {
    async next() {
      while (!prompts.length) await new Promise(resolve => { wake = resolve; });
      return prompts.shift();
    },
    close() { input.close(); process.stdin.pause(); },
  };
}

function git(...args) {
  const result = spawnSync("git", args, { encoding: "utf8" });
  if (result.status !== 0) throw new Error(`Git ${args[0]} failed: ${result.stderr}`);
  return result.stdout.trim();
}

function commitChange(change) {
  if (!change) return git("rev-parse", "HEAD");
  if (typeof change.path !== "string" || typeof change.contents !== "string") throw new Error("Stub change requires path and contents");
  const destination = path.resolve(change.path);
  const relative = path.relative(process.cwd(), destination);
  if (!relative || relative.startsWith("..") || path.isAbsolute(relative) || relative.split(path.sep).includes(".git")) throw new Error("Stub change must be inside its run checkout");
  mkdirSync(path.dirname(destination), { recursive: true });
  writeFileSync(destination, change.contents);
  git("add", "--", relative);
  git("-c", "user.name=Ticketry desktop stub", "-c", "user.email=ticketry-stub@example.test", "commit", "-m", `Desktop subtree: ${relative}`);
  return git("rev-parse", "HEAD");
}

/** Uses only its authenticated MCP run, real Git and real terminal handoffs. */
export async function runPipelineStub({ launch, run, identity, bridge, readControl, waitForSignal, emitHook, retryMillis, signalTimeoutMillis }) {
  const queue = promptQueue();
  let prompt = launch.prompt;
  try {
    for (;;) {
      const match = prompt.match(/Merge step \(attempt (\d+) of 3/);
      const phase = match ? "Merge" : "Agent";
      const attempt = match ? Number(match[1]) : 1;
      const baseTip = match ? prompt.match(/^Base tip SHA: ([a-f0-9]{40,64})$/m)?.[1] : undefined;
      if (match && !baseTip) throw new Error("Merge prompt has no Base tip SHA");
      let control = readControl();
      const start = { ...identity, phase, attempt, cwd: process.cwd(), base_tip: baseTip, monotonic_ns: monotonicNow() };
      appendFileSync(run.steps, `${JSON.stringify({ ...start, event: "start" })}\n`);
      const mode = phase === "Merge" ? control.mergeMode ?? "complete" : control.mode;
      if (mode === "hold") {
        await waitForSignal(phase === "Merge" ? run.mergeRelease(attempt) : run.release, signalTimeoutMillis());
        control = readControl();
      }
      let commit;
      const success = phase !== "Merge" || control.merge !== "fail";
      if (phase === "Agent") commit = commitChange(control.change);
      else {
        if (success) git("rebase", baseTip);
        commit = git("rev-parse", "HEAD");
      }
      // The production handoff waits for Codex's ready composer before it
      // pastes the next step into this same terminal.
      console.log("› Ask Codex to do anything");
      const response = await bridge.callTool("complete_pipeline_step", { success }, { retryMillis: retryMillis() });
      const body = response.result ?? response;
      const result = body.structuredContent ?? body.content?.filter(block => block.type === "text")
        .map(block => { try { return JSON.parse(block.text); } catch { return undefined; } }).find(value => value?.ok !== undefined);
      if (!result?.ok) throw new Error(`Ticketry MCP refused pipeline completion: ${JSON.stringify(response)}`);
      const completion = { ...start, event: "completion", success, commit, pipeline_status: result.status, monotonic_ns: monotonicNow() };
      appendFileSync(run.steps, `${JSON.stringify(completion)}\n`);
      writeFileSync(run.moved, JSON.stringify({ ...identity, moved_to: "pipeline", ...completion }));
      emitHook("PostToolUse");
      emitHook("Stop");
      if (["succeeded", "held", "cancelled", "failed"].includes(result.status)) {
        writeFileSync(run.completion, JSON.stringify({ ...identity, ...completion, pid: process.pid, bridge_pids: bridge.pids, ended_at: new Date().toISOString() }));
        return;
      }
      prompt = await queue.next();
      emitHook("UserPromptSubmit");
    }
  } finally { queue.close(); }
}
