import { mkdirSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const studioRoot = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
export const sprintProviderFixture = join(studioRoot, "e2e", "fixtures", "sprint-provider.mjs");

/** The code that pairs a browser phone with any e2e stack; it never expires. */
export const phoneLinkCode = "ABCD-2345";

const quoteShell = (value) => "'" + value.replaceAll("'", "'\"'\"'") + "'";

/** Where each agent of one profile keeps its settings and the folders it trusts. */
export const providerHomes = (dataDirectory) => ({
  CODEX_HOME: join(dataDirectory, "codex-home"),
  CLAUDE_CONFIG_DIR: join(dataDirectory, "claude-home"),
  GEMINI_CLI_HOME: join(dataDirectory, "gemini-home"),
});

/**
 * Writes the provider fixtures a profile needs before its server starts. Both
 * the Playwright config and the warm pool call this, so a server booted ahead
 * of its test sees the same profile as one Playwright starts itself.
 */
export function prepareStackProfile(dataDirectory, { interpreter = process.execPath } = {}) {
  const providerDirectory = join(dataDirectory, "provider-fixture");
  mkdirSync(providerDirectory, { recursive: true });
  // Trusting a folder writes to the agents' own settings, never the developer's.
  for (const home of Object.values(providerHomes(dataDirectory))) mkdirSync(home, { recursive: true });
  // Interactive launch discovery probes the approved absolute executable with a
  // clean environment, so its wrapper binds the current interpreter explicitly.
  const fixtureTools = join(dataDirectory, "fixture-tools");
  mkdirSync(fixtureTools, { recursive: true });
  const fixtureCodex = join(fixtureTools, "codex");
  writeFileSync(fixtureCodex, `#!/bin/sh
exec ${quoteShell(interpreter)} ${quoteShell(sprintProviderFixture)} "$@"
`, { mode: 0o755 });
  writeFileSync(join(dataDirectory, "approved-executables.json"), JSON.stringify({
    tools: [{ tool: "codex", path: fixtureCodex }],
  }));
  return { providerDirectory, fixtureCodex };
}

/** Environment for `scripts/web-dev.mjs` serving one e2e profile in one edition. */
export function stackServerEnvironment({ dataDirectory, providerDirectory, frontendPort, adapterPort, phoneLinkPort, edition, environment = process.env }) {
  return {
    TICKETRY_EDITION: edition,
    // The debug reconciliation launch chain needs the same finite stack room
    // as the desktop subtree acceptance harness. Preserve explicit overrides.
    RUST_MIN_STACK: environment.RUST_MIN_STACK ?? "16777216",
    MUXED_FRONTEND_PORT: String(frontendPort),
    ...(adapterPort ? { TICKETRY_GRAPHQL_ADAPTER_PORT: String(adapterPort) } : {}),
    MUXED_DATA_DIR: dataDirectory,
    ...providerHomes(dataDirectory),
    MUXED_WORKTREES_DIR: join(dataDirectory, "worktrees"),
    MUXED_FORCE_SQLITE: "true",
    MUXED_TMUX_SOCKET: `ticketry-e2e-${basename(dataDirectory)}`,
    MUXED_APPROVED_CODEX_PATH: sprintProviderFixture,
    TICKETRY_E2E_PROVIDER_DIR: providerDirectory,
    // Vite's `--open` would otherwise start another copy of the app in the
    // developer's own browser for every e2e server.
    BROWSER: "none",
    // A browser suite's chat host is always Off: a developer shell's opt-in
    // must not start a real T3 sidecar under a disposable stack. The adapter
    // starts one only for exactly "1".
    TICKETRY_ADAPTER_CHAT_HOST: "0",
    // The phone app's suite reaches this stack through its own phone link. A
    // port from the developer's shell must not be shared between stacks.
    TICKETRY_PHONE_LINK: "1",
    TICKETRY_PHONE_LINK_CODE: phoneLinkCode,
    TICKETRY_PHONE_LINK_PORT: phoneLinkPort ? String(phoneLinkPort) : undefined,
  };
}
