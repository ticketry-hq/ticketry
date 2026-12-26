import { fileURLToPath } from "node:url";
import path from "node:path";

import { runCommand, startCommand, stopCommand, waitForWeb } from "../../scripts/e2e-verify/web-process.mjs";
import { resolveTauriCliPath, selectFrontendPort } from "./desktop-dev.mjs";
import { resolveEditionBuild } from "./edition-build-policy.mjs";

export const studioRoot = fileURLToPath(new URL("..", import.meta.url));
/** Fixed in `vite.phone.config.ts` and the phone's `tauri.conf.json`. */
const phonePagePort = 5190;
const phonePage = `http://127.0.0.1:${phonePagePort}/phone.html`;
const pageStartTimeoutMs = 60_000;

/**
 * The Tauri CLI looks for `src-tauri` first, which is the desktop app, so the
 * phone package is named outright. Its page lives in `studio`.
 */
export function phoneTauriEnvironment(environment = process.env) {
  return {
    ...resolveEditionBuild(environment).environment,
    TAURI_APP_PATH: path.join(studioRoot, "src-tauri/crates/app/ticketry-phone"),
    TAURI_FRONTEND_PATH: studioRoot,
  };
}

/** A development window keeps its own sign-in beside the installed app's. */
export function phoneTauriDevArguments(tauriCli) {
  const config = { identifier: "com.ticketry.phone.dev" };
  return [tauriCli, "dev", "--no-watch", "--config", JSON.stringify(config)];
}

/**
 * Serves the phone page and opens its window until the window closes, the page
 * server stops, or `signal` aborts. Nothing it started is left running.
 */
export async function runPhoneDev({
  environment = process.env,
  signal,
  log = process.stdout,
  boundaries = {},
} = {}) {
  const {
    selectPort = selectFrontendPort,
    start = startCommand,
    stop = stopCommand,
    waitForPage = waitForWeb,
    run = runCommand,
  } = boundaries;
  await selectPort({ requestedPort: phonePagePort }).catch(() => {
    throw new Error(`port ${phonePagePort} is in use; stop the other phone page server first`);
  });
  const options = { cwd: studioRoot, env: phoneTauriEnvironment(environment), log };
  const page = start(["bun", "run", "phone:page"], options);
  const pageStopped = new AbortController();
  page.once("exit", () => pageStopped.abort(new Error("the phone page server stopped")));
  const ended = signal ? AbortSignal.any([signal, pageStopped.signal]) : pageStopped.signal;
  try {
    await waitForPage(phonePage, page, pageStartTimeoutMs, ended);
    await run([process.execPath, ...phoneTauriDevArguments(resolveTauriCliPath())], {
      ...options,
      signal: ended,
    });
  } finally {
    await stop(page);
  }
}

/** Runs `work` until it ends or the person stops it, which is not a failure. */
export async function runUntilStopped(work) {
  const stopped = new AbortController();
  for (const name of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(name, () => stopped.abort());
  try {
    await work(stopped.signal);
  } catch (error) {
    if (stopped.signal.aborted) return;
    console.error(`Phone app: ${error.message}`);
    process.exitCode = 1;
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await runUntilStopped((signal) => {
    console.log(resolveEditionBuild().description);
    return runPhoneDev({ signal });
  });
}
