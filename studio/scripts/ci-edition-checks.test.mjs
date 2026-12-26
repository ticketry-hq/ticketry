import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import test from "node:test";

import { editionFeatureArguments, resolveEditionBuild } from "./edition-build-policy.mjs";

// CODING-2867 — CI typechecks, tests and builds every edition on each change.
// The workflow is read as text: each job is the block indented under `jobs:`
// until the next job key; each step starts at its `- name:` line.
const workflow = readFileSync(new URL("../../.github/workflows/ci.yml", import.meta.url), "utf8");
const manifest = JSON.parse(readFileSync(new URL("../../config/editions.json", import.meta.url), "utf8"));

function jobBlock(name) {
  const lines = workflow.split("\n");
  const start = lines.indexOf(`  ${name}:`);
  assert.notEqual(start, -1, `ci.yml has no ${name} job`);
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((line) => /^ {2}\S/.test(line));
  return [lines[start], ...(end === -1 ? rest : rest.slice(0, end))].join("\n");
}

function steps(job) {
  return job.split(/\n(?= {6}- )/).slice(1);
}

/** The matrix `include` entries as flat key/value maps. */
function matrixLegs(job) {
  const include = job.slice(job.indexOf("include:"));
  return include
    .split(/\n {10}- /)
    .slice(1)
    .map((entry) => Object.fromEntries(
      entry.split("\n")
        .map((line) => line.trim().match(/^([\w-]+): (.+)$/))
        .filter(Boolean)
        .map(([, key, value]) => [key, value.replace(/^"|"$/g, "")]),
    ));
}

const guard = (block) => block.match(/ {4}if: >-\n((?: {6}.+\n)+)/)?.[1];
const editionJob = () => jobBlock("editions");

test("the edition job runs one leg per manifest edition, named for it, without cancelling the other", () => {
  const job = editionJob();
  assert.match(job, /name: .*\$\{\{ matrix\.edition \}\}/);
  assert.match(job, /fail-fast: false/);
  assert.deepEqual(matrixLegs(job).map((leg) => leg.edition).sort(), [...manifest.editions].sort());
  assert.match(job, /\n {6}TICKETRY_EDITION: \$\{\{ matrix\.edition \}\}\n/);
});

test("each leg runs typecheck, Vitest, frontend build, Rust tests and release contract tests under its edition", () => {
  const named = steps(editionJob()).filter((step) => /- name: .*\$\{\{ matrix\.edition \}\}/.test(step));
  const runs = (pattern) => named.filter((step) => pattern.test(step));
  for (const [label, pattern] of [
    ["typecheck", /run: bun run typecheck\n/],
    ["Vitest", /run: bun run --cwd studio \$\{\{ matrix\.vitest \}\}\n/],
    ["frontend build", /run: bun run --cwd studio build\n/],
    ["Rust tests", /cargo test --manifest-path studio\/src-tauri\/Cargo\.toml\s+(?:-p [\w-]+\s+)*--features \$\{\{ matrix\.cargo-features \}\}/],
    ["release contract tests", /bun run --cwd studio release:test\n[\s\S]*bun run --cwd studio release:validate/],
  ]) {
    assert.equal(runs(pattern).length, 1, `no edition-named ${label} step in the edition job`);
  }
});

test("the Pocock leg runs the Pocock Vitest config and Rust without edition-core; core runs the core config and edition-core", () => {
  const legs = Object.fromEntries(matrixLegs(editionJob()).map((leg) => [leg.edition, leg]));
  assert.equal(legs.pocock.vitest, "test:pocock");
  assert.equal(legs.core.vitest, "test");
  for (const edition of manifest.editions) {
    const expected = editionFeatureArguments(resolveEditionBuild({ TICKETRY_EDITION: edition }), ["native-libghostty", "agent-chat"]);
    assert.deepEqual(["--features", legs[edition]["cargo-features"]], expected, `${edition} leg Cargo features`);
  }
  assert.doesNotMatch(legs.pocock["cargo-features"], /edition-core/);
});

// CODING-2934 — `cargo test` at the workspace root runs only its one default
// member, the root package; dependencies are compiled, never tested. Each leg
// therefore names the packages owning the edition suites next to the root
// integration package, all under the leg's single `--features` selection.
const EDITION_SUITE_OWNERS = {
  ticketry: "tests",
  "ticketry-edition": "crates/foundation/ticketry-edition/src/tests.rs",
  "ticketry-mcp": "crates/surfaces/ticketry-mcp/src/edition_tests.rs",
  "ticketry-desktop": "crates/app/ticketry-desktop/src/desktop/edition_peripherals_tests.rs",
  "ticketry-dev-tools": "crates/app/ticketry-dev-tools/src/bin/ticketry_graphql_adapter/runtime_configuration.rs",
  "ticketry-agent-execution": "crates/execution/ticketry-agent-execution/src/sprint_suggestions/graphql_tests.rs",
  // Not an edition suite: the T3 chat-host crate's own suites run on every leg.
  "ticketry-chat-host": "crates/execution/ticketry-chat-host/src/route_verdict_tests.rs",
  // Nor are these: the phone link's and the phone app's suites run on every leg.
  "ticketry-phone-link": "crates/surfaces/ticketry-phone-link/tests/it/main.rs",
  "ticketry-phone": "crates/app/ticketry-phone/src/phone_session_tests/mod.rs",
};

test("each leg's Rust tests run the root integration package and every edition suite owner", () => {
  const rust = steps(editionJob()).find((step) => /- name: Rust tests /.test(step));
  assert.ok(rust, "the edition job has no Rust tests step");
  const command = rust.slice(rust.indexOf("cargo test")).replace(/\s+/g, " ");
  const packages = [...command.matchAll(/ (?:-p|--package) ([\w-]+)/g)].map(([, name]) => name);
  assert.deepEqual(packages.sort(), Object.keys(EDITION_SUITE_OWNERS).sort());
  assert.doesNotMatch(command, / --(?:lib|bins?|tests?|exclude)\b/, "a target filter would skip owned suites");
  assert.match(command, / --features \$\{\{ matrix\.cargo-features \}\}/);
  for (const [name, suite] of Object.entries(EDITION_SUITE_OWNERS)) {
    assert.ok(existsSync(new URL(`../src-tauri/${suite}`, import.meta.url)), `${name} no longer owns ${suite}`);
  }
});

test("the edition job keeps the desktop job's repository-only guard and owns the shared checks", () => {
  assert.ok(guard(jobBlock("desktop")), "the desktop job lost its repository-only guard");
  assert.equal(guard(editionJob()), guard(jobBlock("desktop")));
  const desktop = jobBlock("desktop");
  assert.doesNotMatch(desktop, /cargo test|bun run typecheck|release:test/);
  assert.match(desktop, /run: bun run --cwd studio test:e2e:desktop\n/);
});

test("the release contract tests run even when the Rust tests fail", () => {
  const release = steps(editionJob()).find((step) => step.includes("release:test"));
  assert.match(release, /\n {8}if: \$\{\{ !cancelled\(\) \}\}\n/);
});

// `cache-on-failure` would also save what a cancelled run had compiled so far,
// under a key that later runs restore but never replace.
test("a failed run saves its Rust cache only after its Rust step ran", () => {
  assert.doesNotMatch(workflow, /cache-on-failure/);
  for (const [name, id] of [
    ["desktop", "desktop-acceptance"], ["editions", "rust-tests"], ["desktop-subtree", "desktop-subtree"],
  ]) {
    const job = steps(jobBlock(name));
    const index = job.findIndex((step) => step.includes(`\n        id: ${id}\n`));
    assert.notEqual(index, -1, `${name} has no ${id} step`);
    assert.ok(job[index + 1].includes(`if: failure() && steps.${id}.outcome == 'failure'`), name);
    assert.ok(job[index + 1].includes('echo "CACHE_ON_FAILURE=true" >> "$GITHUB_ENV"'), name);
  }
});

test("each job's libghostty cache is keyed by the SDK it finds", () => {
  for (const name of ["desktop", "editions", "desktop-subtree"]) {
    const job = steps(jobBlock(name));
    const cache = job.findIndex((step) => step.includes("name: Cache prebuilt libghostty"));
    assert.match(job[cache - 1], /id: xcode-sdk\n/, name);
    assert.match(job[cache], /key: libghostty-.*steps\.xcode-sdk\.outputs\.key/, name);
  }
});
