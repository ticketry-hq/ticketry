import { spawn } from "node:child_process";
import { copyFileSync, cpSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { setTimeout as delay } from "node:timers/promises";
import { captureProcessTree, signalProcessTree, waitProcessTree } from "../../scripts/e2e-verify/process-tree.mjs";
import { agentChatDescription, agentChatFeatureArguments, agentChatPageEnvironment } from "./agent-chat-build-policy.mjs";
import { resolveEditionBuild, editionFeatureArguments } from "./edition-build-policy.mjs";

const studioRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

/** Run an acceptance build command with a cancellable process tree. */
export async function runDesktopBuildCommand(command, args, { signal, environment = process.env } = {}) {
  if (signal?.aborted) throw new Error("Desktop build cancelled");
  await new Promise((resolve, reject) => {
    const child = spawn(command, args, { cwd: studioRoot, env: environment, stdio: "inherit", detached: true });
    let stopPromise;
    const stop = () => stopPromise ??= (async () => {
      const tree = await captureProcessTree(child.pid);
      signalProcessTree(tree, "SIGTERM");
      // Keep the captured tree after the leader exits: detached descendants
      // are otherwise reparented and disappear from its ancestry.
      await delay(2_000);
      signalProcessTree(tree, "SIGKILL");
      await waitProcessTree(tree, { timeoutMs: 5_000 });
    })();
    const handleAbort = () => { void stop().catch(() => {}); };
    signal?.addEventListener("abort", handleAbort, { once: true });
    child.once("error", finish);
    child.once("exit", (code) => finish(signal?.aborted ? new Error("Desktop build cancelled")
      : code === 0 ? undefined : new Error(`${command} ${args.join(" ")} exited ${code}`)));
    async function finish(error) {
      signal?.removeEventListener("abort", handleAbort);
      try { await stopPromise; } catch (cleanupError) { reject(cleanupError); return; }
      if (error) reject(error); else resolve();
    }
  });
}

/** `--features` for the acceptance build: the harness feature, the edition's, and chat when asked. */
export function desktopAcceptanceFeatureArguments(environment) {
  const edition = resolveEditionBuild(environment);
  return editionFeatureArguments(edition, ["desktop-acceptance", ...agentChatFeatureArguments(edition.environment)]);
}

/** Shared debug acceptance build; callers decide when to warm it up. */
export async function buildDesktopAcceptance({ signal, environment = process.env } = {}) {
  const edition = resolveEditionBuild(environment);
  environment = { ...edition.environment, ...agentChatPageEnvironment(edition.environment) };
  const agentChat = agentChatDescription(environment);
  if (agentChat) console.log(agentChat);
  // Native libghostty ships as a default Cargo feature.
  await runDesktopBuildCommand("npm", ["run", "libghostty:prepare"], { signal, environment });
  // Tauri's externalBin resource must exist in a fresh checkout.
  // Run the existing synchronous preparer in a cancellable subprocess.
  await runDesktopBuildCommand(process.execPath, ["--input-type=module", "-e",
    'import { prepareDesktopHookRunner } from "./scripts/desktop-hook-runner.mjs"; '
      + `prepareDesktopHookRunner({ root: ${JSON.stringify(path.resolve(studioRoot, ".."))} });`], { signal, environment });
  await runDesktopBuildCommand("npm", ["exec", "tauri", "build", "--", "--debug",
    "--no-bundle", ...desktopAcceptanceFeatureArguments(environment)], { signal, environment });
}

export function stageNativeGhosttyResources(applicationDirectory) {
  copyFileSync(
    path.join(studioRoot, "src-tauri", "native", "ticketry-ghostty.conf"),
    path.join(applicationDirectory, "ticketry-ghostty.conf"),
  );
  const resources = path.join(studioRoot, "src-tauri", "vendor", "libghostty", "resources");
  for (const resource of ["ghostty", "terminfo"]) {
    cpSync(
      path.join(resources, resource),
      path.join(applicationDirectory, resource),
      { recursive: true },
    );
  }
}

