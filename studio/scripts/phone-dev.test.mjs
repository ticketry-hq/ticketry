import assert from "node:assert/strict";
import { EventEmitter } from "node:events";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";

import { phoneBuildCommands } from "./phone-build.mjs";
import { phoneTauriDevArguments, phoneTauriEnvironment, runPhoneDev, studioRoot } from "./phone-dev.mjs";

/** Records what a run starts and stops, in order, without starting anything. */
function harness(overrides = {}) {
  const steps = [];
  const page = new EventEmitter();
  return {
    steps,
    page,
    boundaries: {
      selectPort: async () => steps.push("port free"),
      start: (command, options) => {
        steps.push(`start ${command.join(" ")}`);
        assert.equal(options.cwd, studioRoot);
        return page;
      },
      stop: async (child) => {
        assert.equal(child, page);
        steps.push("stop page");
      },
      waitForPage: async (url) => steps.push(`page ${url}`),
      run: async (command) => steps.push(`window ${command[2]}`),
      ...overrides,
    },
  };
}

test("the page is served before the window opens and stops after it closes", async () => {
  const { boundaries, steps } = harness();
  await runPhoneDev({ environment: {}, boundaries });
  assert.deepEqual(steps, [
    "port free",
    "start bun run phone:page",
    "page http://127.0.0.1:5190/phone.html",
    "window dev",
    "stop page",
  ]);
});

test("an occupied port starts nothing", async () => {
  const { boundaries, steps } = harness({
    selectPort: async () => { throw new Error("taken"); },
  });
  await assert.rejects(runPhoneDev({ environment: {}, boundaries }), /port 5190 is in use/);
  assert.deepEqual(steps, []);
});

for (const [name, end] of [
  ["the person stops the launcher", ({ stopped }) => stopped.abort(new Error("ended"))],
  ["the page server stops", ({ page }) => page.emit("exit", 1)],
]) {
  test(`the window closes when ${name}`, async () => {
    const stopped = new AbortController();
    const { boundaries, page, steps } = harness({
      run: (_command, { signal }) => new Promise((_resolve, reject) => {
        signal.addEventListener("abort", () => {
          steps.push("window stopped");
          reject(signal.reason);
        });
        end({ page, stopped });
      }),
    });
    await assert.rejects(runPhoneDev({ environment: {}, signal: stopped.signal, boundaries }));
    assert.deepEqual(steps.slice(-2), ["window stopped", "stop page"]);
  });
}

test("the Tauri CLI is pointed at the phone package, never at the desktop app", () => {
  const environment = phoneTauriEnvironment({ KEPT: "yes" });
  const configuration = JSON.parse(readFileSync(path.join(environment.TAURI_APP_PATH, "tauri.conf.json"), "utf8"));
  assert.equal(configuration.identifier, "com.ticketry.phone");
  assert.equal(configuration.build.devUrl, "http://127.0.0.1:5190");
  assert.ok(existsSync(path.join(environment.TAURI_FRONTEND_PATH, "phone.html")));
  assert.equal(environment.KEPT, "yes");
  assert.equal(environment.TICKETRY_EDITION, "pocock");
  assert.throws(() => phoneTauriEnvironment({ TICKETRY_EDITION: "other" }), /TICKETRY_EDITION/);
});

test("development and the built app keep separate sign-ins", () => {
  const [cli, command, ...rest] = phoneTauriDevArguments("/cli.js");
  assert.deepEqual([cli, command, rest[0]], ["/cli.js", "dev", "--no-watch"]);
  assert.deepEqual(JSON.parse(rest[2]), { identifier: "com.ticketry.phone.dev" });
});

test("the build makes the page before the app that contains it", () => {
  assert.deepEqual(phoneBuildCommands("/cli.js").map((command) => command.slice(1, 3)), [
    ["run", "phone:page:build"],
    ["/cli.js", "build"],
  ]);
});

test("the phone scripts exist and none prepares libghostty", () => {
  const { scripts } = JSON.parse(readFileSync(path.join(studioRoot, "package.json"), "utf8"));
  const root = JSON.parse(readFileSync(path.join(studioRoot, "../package.json"), "utf8")).scripts;
  for (const name of ["phone:dev", "phone:build", "phone:iphone", "phone:page"]) {
    assert.ok(scripts[name], name);
    assert.equal(scripts[`pre${name}`], undefined);
    assert.equal(root[name], `bun run --cwd studio ${name}`);
  }
});

test("every page command is granted to the phone window and to nothing wider", () => {
  const crate = phoneTauriEnvironment({}).TAURI_APP_PATH;
  const read = (file) => readFileSync(path.join(crate, file), "utf8");
  const commands = (source) => [...new Set([...source.matchAll(/\bphone_[a-z_]+/g)].map(([name]) => name))].sort();
  const declared = commands(read("build.rs"));
  assert.deepEqual(declared, commands(read("src/lib.rs").split("generate_handler!")[1]));
  const capability = JSON.parse(read("capabilities/phone-main.json"));
  assert.deepEqual(capability.windows, ["main"]);
  assert.equal(capability.remote, undefined);
  assert.deepEqual(
    [...capability.permissions].sort(),
    ["core:default", ...declared.map((name) => `allow-${name.replaceAll("_", "-")}`)].sort(),
  );
});
