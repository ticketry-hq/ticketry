import assert from "node:assert/strict";
import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { Readable } from "node:stream";
import test from "node:test";
import { productIdentity } from "./product-identity.mjs";
import {
  formatWebFrontendLogPayload,
  webFrontendLogPlugin,
} from "../studio/scripts/web-frontend-log-plugin.mjs";
import { loadWebDevDefaults } from "./web-dev-defaults.mjs";

import {
  buildGraphqlAdapterCommand,
  buildWebChildEnvironment,
  buildWebDevelopmentEnvironment,
  buildWebFrontendCommand,
  buildWebHookRunnerCommand,
  cleanupTemporaryWebLaunch,
  configuredWebPort,
  graphqlAdapterCargoArguments,
  main,
  parseWebDevOptions,
  planWebLaunch,
  selectPhoneLinkPort,
  selectWebPort,
  waitUntilGraphqlReady,
  withWebFileLogging,
} from "./web-dev.mjs";

const installedDataDirectory = path.join(
  "/users/ticketry/.config",
  productIdentity.defaultDataDirectoryName,
);

test("local web defaults apply without overriding explicit environment", () => {
  const directory = mkdtempSync(path.join(tmpdir(), "ticketry-web-defaults-test-"));
  const configPath = path.join(directory, "web-defaults.json");
  writeFileSync(configPath, JSON.stringify({
    environment: {
      MUXED_DATA_DIR: "/configured/data",
      TICKETRY_GRAPHQL_ADAPTER_PORT: "8794",
      MUXED_TMUX_SOCKET: "configured-socket",
    },
    logToFile: true,
  }));

  assert.deepEqual(loadWebDevDefaults({
    configPath,
    environment: { MUXED_DATA_DIR: "/explicit/data", PRESERVED: "yes" },
  }), {
    environment: {
      MUXED_DATA_DIR: "/explicit/data",
      TICKETRY_GRAPHQL_ADAPTER_PORT: "8794",
      MUXED_TMUX_SOCKET: "configured-socket",
      PRESERVED: "yes",
    },
    logToFile: true,
    reuseGraphqlAdapter: false,
  });
  rmSync(directory, { recursive: true });
});

test("missing local web defaults preserve the existing launcher behavior", () => {
  assert.deepEqual(loadWebDevDefaults({
    configPath: "/missing/ticketry-web-defaults.json",
    environment: { PRESERVED: "yes" },
  }), {
    environment: { PRESERVED: "yes" },
    logToFile: false,
    reuseGraphqlAdapter: false,
  });
});

test("authoritative local web defaults replace inherited profile settings", () => {
  const directory = mkdtempSync(path.join(tmpdir(), "ticketry-web-override-test-"));
  const configPath = path.join(directory, "web-defaults.json");
  writeFileSync(configPath, JSON.stringify({
    environment: {
      MUXED_DATA_DIR: "/configured/data",
      TICKETRY_GRAPHQL_ADAPTER_PORT: "8794",
    },
    overrideEnvironment: true,
    reuseGraphqlAdapter: true,
  }));

  const defaults = loadWebDevDefaults({
    configPath,
    environment: { MUXED_DATA_DIR: "/inherited/data" },
  });
  assert.deepEqual(defaults.environment, {
    MUXED_DATA_DIR: "/configured/data",
    TICKETRY_GRAPHQL_ADAPTER_PORT: "8794",
  });
  assert.equal(defaults.reuseGraphqlAdapter, true);
  rmSync(directory, { recursive: true });
});

test("adapter reuse validates configured ports without requiring availability", () => {
  assert.equal(configuredWebPort("8799", "adapter"), 8799);
  assert.throws(() => configuredWebPort("occupied", "adapter"), /adapter must be a port/);
  assert.throws(() => configuredWebPort("70000", "adapter"), /adapter must be a port/);
});

test("web development accepts the disposable-data and file-logging options", () => {
  assert.deepEqual(parseWebDevOptions([]), {
    developmentProfile: false,
    temporarySqlite: false,
    logToFile: false,
  });
  assert.deepEqual(parseWebDevOptions(["--temp-sqlite"]), {
    developmentProfile: false,
    temporarySqlite: true,
    logToFile: false,
  });
  assert.deepEqual(parseWebDevOptions(["--", "--log-to-file"]), {
    developmentProfile: false,
    temporarySqlite: false,
    logToFile: true,
  });
  assert.deepEqual(parseWebDevOptions(["--log-to-file", "--temp-sqlite"]), {
    developmentProfile: false,
    temporarySqlite: true,
    logToFile: true,
  });
  assert.deepEqual(parseWebDevOptions(["--development-profile"]), {
    developmentProfile: true,
    temporarySqlite: false,
    logToFile: false,
  });
  assert.throws(() => parseWebDevOptions(["--unknown"]), /usage: bun run web/);
});

test("web file logging reaches the browser and Rust adapter only when requested", () => {
  const inherited = {
    PRESERVED: "yes",
    MUXED_DEVELOPMENT_LOG_PATH: "/stale/log",
    VITE_TICKETRY_WEB_FILE_LOGGING: "true",
  };
  assert.deepEqual(withWebFileLogging(inherited, {
    enabled: false,
    logPath: "/workspace/ticketry.log",
  }), { PRESERVED: "yes" });
  assert.deepEqual(withWebFileLogging(inherited, {
    enabled: true,
    logPath: "/workspace/ticketry.log",
  }), {
    PRESERVED: "yes",
    MUXED_DEVELOPMENT_LOG_PATH: "/workspace/ticketry.log",
    VITE_TICKETRY_WEB_FILE_LOGGING: "true",
  });
});

test("web frontend logging validates and flattens browser records", () => {
  assert.equal(
    formatWebFrontendLogPayload({ level: "error", message: "move failed\nconflict" }),
    "[frontend][error] move failed\\nconflict",
  );
  assert.equal(formatWebFrontendLogPayload({ level: "fatal", message: "no" }), null);
  assert.equal(formatWebFrontendLogPayload({ level: "info", message: 42 }), null);
});

test("web frontend logging exposes its route only when enabled", async () => {
  let disabledMiddleware;
  webFrontendLogPlugin({ enabled: false }).configureServer({
    middlewares: { use(candidate) { disabledMiddleware = candidate; } },
  });
  assert.equal(disabledMiddleware, undefined);

  let middleware;
  const lines = [];
  webFrontendLogPlugin({
    enabled: true,
    writeLine(line) { lines.push(line); },
  }).configureServer({
    middlewares: { use(candidate) { middleware = candidate; } },
  });

  const request = Readable.from([
    Buffer.from(JSON.stringify({ level: "info", message: "story move complete" })),
  ]);
  request.url = "/__ticketry/frontend-log";
  request.method = "POST";
  const headers = new Map();
  const response = {
    statusCode: 0,
    setHeader(name, value) { headers.set(name, value); },
    end(body = "") { this.body = body; },
  };
  await middleware(request, response, () => assert.fail("route should be handled"));

  assert.equal(response.statusCode, 204);
  assert.equal(response.body, "");
  assert.equal(headers.get("cache-control"), "no-store");
  assert.deepEqual(lines, ["[frontend][info] story move complete"]);
});

test("an explicit data directory bypasses product data discovery", () => {
  let discoveryCalls = 0;
  const launch = buildWebDevelopmentEnvironment({
    cwd: "/repository",
    environment: { MUXED_DATA_DIR: "../ticketry-web-data", PRESERVED: "yes" },
    resolveProductData() {
      discoveryCalls += 1;
    },
  });
  assert.equal(launch.dataDirectory, "/ticketry-web-data");
  assert.equal(launch.productDataDirectory, null);
  assert.equal(launch.temporaryProfile, false);
  assert.equal(discoveryCalls, 0);
  assert.equal(launch.environment.PRESERVED, "yes");
  assert.equal(launch.environment.MUXED_DATA_DIR, "/ticketry-web-data");
  assert.equal("MUXED_FORCE_SQLITE" in launch.environment, false);
  assert.match(launch.environment.MUXED_TMUX_SOCKET, /^muxed-dev-[0-9a-f]{16}$/);
  assert.equal("WORKTRACKER_BASE_URL" in launch.environment, false);
});

test("web development uses the installed desktop profile and tmux namespace", () => {
  const calls = [];
  const launch = buildWebDevelopmentEnvironment({
    cwd: "/repository",
    environment: { HOME: "/users/ticketry" },
    resolveProductData(options) {
      calls.push(options);
      return installedDataDirectory;
    },
  });

  assert.deepEqual(calls, [{
    cwd: "/repository",
    environment: { HOME: "/users/ticketry" },
  }]);
  assert.equal(launch.dataDirectory, installedDataDirectory);
  assert.equal(launch.productDataDirectory, installedDataDirectory);
  assert.equal(launch.temporaryProfile, false);
  assert.equal(launch.temporarySqlite, false);
  assert.equal("MUXED_FORCE_SQLITE" in launch.environment, false);
  assert.equal(launch.environment.MUXED_TMUX_SOCKET, "muxed");
});

test("web development mode uses the desktop per-worktree profile", () => {
  const calls = [];
  const developmentDataDirectory = "/users/ticketry/.config/ticketry-development/repository";
  const launch = buildWebDevelopmentEnvironment({
    cwd: "/repository",
    environment: { HOME: "/users/ticketry" },
    developmentProfile: true,
    resolveProductData() {
      assert.fail("development mode must not resolve product data");
    },
    resolveDevelopmentData(options) {
      calls.push(options);
      return developmentDataDirectory;
    },
  });

  assert.deepEqual(calls, [{
    cwd: "/repository",
    environment: { HOME: "/users/ticketry" },
  }]);
  assert.equal(launch.dataDirectory, developmentDataDirectory);
  assert.equal(launch.developmentProfile, true);
  assert.equal(launch.productDataDirectory, null);
  assert.match(launch.environment.MUXED_TMUX_SOCKET, /^muxed-dev-[0-9a-f]{16}$/);
});

test("an explicit tmux namespace is preserved for the product profile", () => {
  const launch = buildWebDevelopmentEnvironment({
    cwd: "/repository",
    environment: {
      HOME: "/users/ticketry",
      MUXED_TMUX_SOCKET: "ticketry-product-test",
    },
    resolveProductData() {
      return installedDataDirectory;
    },
  });

  assert.equal(launch.environment.MUXED_TMUX_SOCKET, "ticketry-product-test");
});

test("temporary web development creates and cleans one isolated profile", () => {
  const launch = buildWebDevelopmentEnvironment({
    cwd: "/repository",
    environment: {},
    temporarySqlite: true,
  });
  assert.equal(launch.temporarySqlite, true);
  assert.equal(launch.temporaryProfile, true);
  assert.equal(launch.productDataDirectory, null);
  assert.equal(launch.environment.MUXED_FORCE_SQLITE, "true");
  assert.equal(existsSync(launch.dataDirectory), true);
  cleanupTemporaryWebLaunch(launch);
  assert.equal(existsSync(launch.dataDirectory), false);
});

test("web shutdown leaves the shared product profile in place", () => {
  const dataDirectory = mkdtempSync(path.join(tmpdir(), "ticketry-shared-profile-test-"));
  const marker = path.join(dataDirectory, "state.db");
  writeFileSync(marker, "product data");

  cleanupTemporaryWebLaunch({
    dataDirectory,
    temporaryProfile: false,
    environment: { MUXED_TMUX_SOCKET: "muxed" },
  });

  assert.equal(existsSync(marker), true);
  rmSync(dataDirectory, { recursive: true });
});

test("frontend command opens a strict local Vite port", () => {
  assert.deepEqual(buildWebFrontendCommand(5191), [
    "bun", "run", "--bun", "--cwd", "studio", "dev",
    "--host", "127.0.0.1", "--port", "5191", "--strictPort", "--open",
  ]);
});

test("web development builds the hook runner beside Cargo debug binaries", () => {
  assert.deepEqual(buildWebHookRunnerCommand({
    cwd: "/repository",
    platform: "darwin",
  }), {
    command: "cargo",
    args: [
      "build",
      "--locked",
      "--manifest-path",
      "/repository/studio/src-tauri/Cargo.toml",
      "-p",
      "ticketry-hook",
      "--bin",
      "ticketry-hook",
    ],
    output: "/repository/studio/src-tauri/target/debug/ticketry-hook",
  });
});

test("Rust adapter and frontend port selection shift independently", async () => {
  const occupied = new Set([5174, 8790]);
  const isAvailable = async (port) => !occupied.has(port);
  assert.equal(await selectWebPort({ firstPort: 5174, isAvailable }), 5175);
  assert.equal(await selectWebPort({ firstPort: 8790, isAvailable }), 8791);
  await assert.rejects(
    selectWebPort({ requestedPort: 8790, firstPort: 8790, isAvailable }),
    /Requested port 8790 is unavailable/,
  );
});

test("the phone link has a port only when web development asks for it", async () => {
  const isAvailable = async (port) => port !== 45210;
  assert.equal(await selectPhoneLinkPort({}, isAvailable), null);
  assert.equal(await selectPhoneLinkPort({ TICKETRY_PHONE_LINK: "1" }, isAvailable), 45211);
  assert.equal(
    await selectPhoneLinkPort(
      { TICKETRY_PHONE_LINK: "1", TICKETRY_PHONE_LINK_PORT: "50001" },
      isAvailable,
    ),
    50001,
  );
  await assert.rejects(
    selectPhoneLinkPort(
      { TICKETRY_PHONE_LINK: "1", TICKETRY_PHONE_LINK_PORT: "45210" },
      isAvailable,
    ),
    /Requested port 45210 is unavailable/,
  );
});

test("the adapter and the phone page are told the same phone link port", () => {
  const launch = { frontendEnvironment: {}, environment: {} };
  const child = (phoneLinkPort) => buildWebChildEnvironment({
    launch, adapterPort: 8790, hookRunner: "/hook", logToFile: false, logPath: "/log", phoneLinkPort,
  });
  assert.equal(child(45211).TICKETRY_PHONE_LINK_PORT, "45211");
  assert.equal(child(45211).TICKETRY_PHONE_LINK_ORIGIN, "http://127.0.0.1:45211");
  assert.equal(child(null).TICKETRY_PHONE_LINK_ORIGIN, undefined);
});

test("web development stops waiting when the GraphQL adapter exits", async () => {
  await assert.rejects(
    waitUntilGraphqlReady(8790, 180_000, () => true),
    /GraphQL adapter stopped before it became ready/,
  );
});

test("web defaults reject the retired MCP TCP override", () => {
  const directory = mkdtempSync(path.join(tmpdir(), "ticketry-web-retired-port-"));
  const configPath = path.join(directory, "web-defaults.json");
  try {
    writeFileSync(configPath, JSON.stringify({ environment: { MUXED_DESKTOP_MCP_PORT: "8123" } }));
    assert.throws(() => loadWebDevDefaults({ configPath, environment: {} }), /unsupported setting/);
  } finally {
    rmSync(directory, { recursive: true });
  }
});

const adapterRunArguments = (features) => [
  "run", "--locked", "--manifest-path", "studio/src-tauri/Cargo.toml",
  "-p", "ticketry-dev-tools", ...features, "--bin", "ticketry_graphql_adapter",
];

test("web defaults may choose the edition", () => {
  const directory = mkdtempSync(path.join(tmpdir(), "ticketry-web-edition-default-"));
  const configPath = path.join(directory, "web-defaults.json");
  try {
    writeFileSync(configPath, JSON.stringify({ environment: { TICKETRY_EDITION: "core" } }));
    assert.equal(
      loadWebDevDefaults({ configPath, environment: {} }).environment.TICKETRY_EDITION,
      "core",
    );
    assert.equal(
      loadWebDevDefaults({ configPath, environment: { TICKETRY_EDITION: "pocock" } })
        .environment.TICKETRY_EDITION,
      "pocock",
    );
  } finally {
    rmSync(directory, { recursive: true });
  }
});

test("bun run web launches Pocock by default without the core Cargo feature", () => {
  const plan = planWebLaunch({ environment: { PRESERVED: "yes" } });
  assert.equal(plan.editionBuild.edition, "pocock");
  assert.equal(plan.editionBuild.description, "Edition: pocock (default)");
  assert.deepEqual(plan.adapterCommand, ["cargo", ...adapterRunArguments([])]);
  assert.equal(plan.adapterCommand.some((argument) => argument.includes("edition-core")), false);
  assert.deepEqual(plan.environment, { PRESERVED: "yes", TICKETRY_EDITION: "pocock" });
});

test("bun run web builds the core adapter and frontend from one resolved edition", () => {
  const plan = planWebLaunch({ environment: { TICKETRY_EDITION: "core" } });
  assert.equal(plan.editionBuild.description, "Edition: core (explicit)");
  assert.deepEqual(
    plan.adapterCommand,
    ["cargo", ...adapterRunArguments(["--features", "edition-core"])],
  );
  assert.equal(plan.environment.TICKETRY_EDITION, "core");

  const launch = buildWebDevelopmentEnvironment({
    cwd: "/repository",
    environment: plan.environment,
    resolveProductData: () => installedDataDirectory,
  });
  const child = buildWebChildEnvironment({
    launch,
    adapterPort: 8790,
    hookRunner: "/hook",
    logToFile: false,
    logPath: "/log",
  });
  assert.equal(child.TICKETRY_EDITION, "core");
  assert.equal(child.TICKETRY_GRAPHQL_ADAPTER_PORT, "8790");
  assert.equal(child.TICKETRY_GRAPHQL_ADAPTER_HOOK_RUNNER, "/hook");
  assert.equal(child.MUXED_VITE_GRAPHQL_ORIGIN, "http://127.0.0.1:8790");
});

test("a reused GraphQL adapter starts no adapter command", () => {
  const plan = planWebLaunch({
    environment: { TICKETRY_EDITION: "core" },
    reuseGraphqlAdapter: true,
  });
  assert.equal(plan.adapterCommand, null);
  assert.equal(plan.environment.TICKETRY_EDITION, "core");
});

test("a prebuilt adapter binary still runs as-is and the default arguments stay Pocock", () => {
  assert.deepEqual(
    buildGraphqlAdapterCommand({ TICKETRY_GRAPHQL_ADAPTER_BINARY: "/bin/adapter", TICKETRY_EDITION: "core" }),
    ["/bin/adapter"],
  );
  assert.deepEqual(buildGraphqlAdapterCommand({}), ["cargo", ...adapterRunArguments([])]);
  assert.equal(graphqlAdapterCargoArguments.includes("--features"), false);
});

test("an invalid edition stops bun run web before any child process starts", async () => {
  const spawned = [];
  const launcher = {
    spawn: (...call) => { spawned.push(call); throw new Error("spawned"); },
    spawnSync: (...call) => { spawned.push(call); throw new Error("spawned"); },
  };
  await assert.rejects(
    main({
      argv: [],
      loadDefaults: () => ({
        environment: { TICKETRY_EDITION: "Core" },
        logToFile: false,
        reuseGraphqlAdapter: false,
      }),
      launcher,
    }),
    (error) => error.message.includes("TICKETRY_EDITION")
      && error.message.includes("pocock")
      && error.message.includes("core"),
  );
  assert.deepEqual(spawned, []);
  assert.throws(() => planWebLaunch({ environment: { TICKETRY_EDITION: "full" } }), /TICKETRY_EDITION/);
});
