import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { route } from "./route.mjs";

const mac = { platform: "darwin", enrolled: true, env: {}, launcher: "ticketry-cloud" };
const scripts = JSON.parse(readFileSync(new URL("../../studio/package.json", import.meta.url))).scripts;

test("enrolled Macs route portable scripts and preserve suite edition", () => {
  for (const [script, job, edition] of [
    ["build", "web", "pocock"], ["typecheck", "typecheck", "pocock"],
    ["test", "test", "core"], ["test:pocock", "pocock-test", "pocock"],
    ["test:overhaul", "acceptance", "pocock"], ["graphql:drift", "graphql", "pocock"],
    ["test:e2e", "e2e", "pocock"], ["test:e2e:features", "features", "pocock"],
    ["test:e2e:overhaul", "overhaul-e2e", "pocock"],
  ]) {
    assert.deepEqual(route(script, [], mac), ["ticketry-cloud", job, ".", edition]);
    assert.equal(scripts[script], "node ../scripts/codex-cloud/route.mjs " + script);
    assert.ok(scripts["local:" + script]);
  }
  assert.equal(route("build", [], { ...mac, env: { TICKETRY_EDITION: "core" } }).at(-1), "core");
  assert.equal(scripts["test:e2e:feature"], scripts["test:e2e:features"]);
  assert.doesNotMatch(scripts["desktop:build"], /route/);
});

test("Linux, CI, ordinary contributors and explicit local runs use existing commands", () => {
  for (const options of [{platform: "linux"}, {enrolled: false}, {env: {CI: "true"}},
    {env: {GITHUB_ACTIONS: "true"}}, {env: {TICKETRY_LOCAL: "1"}}]) {
    assert.deepEqual(route("build", ["--mode", "staging"], {...mac, ...options}),
      ["bun", "run", "local:build", "--mode", "staging"]);
  }
});

test("keep focused tests and feature inspection local, preserve Cloud selectors", () => {
  assert.deepEqual(route("test", ["a.test.tsx", "--maxWorkers=1"], mac),
    ["bun", "run", "local:test", "a.test.tsx", "--maxWorkers=1"]);
  assert.equal(route("test:e2e:features", ["--check"], mac)[0], "bun");
  assert.deepEqual(route("test:e2e:features", ["--feature", "issues,projects"], mac),
    ["ticketry-cloud", "features", ".", "pocock", "--selector", "issues,projects"]);
  assert.deepEqual(route("test:e2e", ["e2e/features/projects.spec.ts"], mac),
    ["ticketry-cloud", "e2e", ".", "pocock", "--selector", "e2e/features/projects.spec.ts"]);
  assert.throws(() => route("test", ["--watch"], mac), /extra arguments/);
  assert.throws(() => route("build", [], {...mac, env: {TICKETRY_EDITION: "other"}}), /Choose/);
});
