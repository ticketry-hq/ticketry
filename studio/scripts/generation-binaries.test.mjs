import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

import { executablePaths, GENERATION_BINARIES } from "./generation-binaries.mjs";

const artifact = (name, kind = "bin") => JSON.stringify({
  reason: "compiler-artifact",
  target: { name, kind: [kind] },
  executable: kind === "bin" ? `/elsewhere/debug/${name}` : null,
});

test("binary paths come from Cargo's messages", () => {
  const paths = executablePaths([
    artifact("ticketry_dev_tools", "lib"),
    ...GENERATION_BINARIES.map((name) => artifact(name)),
    JSON.stringify({ reason: "build-finished", success: true }),
    "",
  ].join("\n"));
  assert.equal(paths.export_foundation_schema, "/elsewhere/debug/export_foundation_schema");
  assert.deepEqual(Object.keys(paths).sort(), [...GENERATION_BINARIES].sort());
});

test("a binary Cargo did not report is named", () => {
  assert.throws(
    () => executablePaths(GENERATION_BINARIES.slice(1).map((name) => artifact(name)).join("\n")),
    new RegExp(GENERATION_BINARIES[0]),
  );
});

test("every generation binary is declared by the development tools crate", () => {
  const manifest = readFileSync(
    new URL("../src-tauri/crates/app/ticketry-dev-tools/Cargo.toml", import.meta.url), "utf8");
  for (const name of GENERATION_BINARIES) assert.ok(manifest.includes(`name = "${name}"`), name);
});
