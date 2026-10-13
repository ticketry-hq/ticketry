import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

// CODING-2933 — Bun runs the `pre<script>` hooks before the Node entry points
// that resolve TICKETRY_EDITION. These checks drive the real package scripts
// with `sh` shimmed so native libghostty preparation only leaves a sentinel.
const studioRoot = fileURLToPath(new URL("..", import.meta.url));
const preparationSentinel = "native libghostty preparation ran";

function runPackageScript(script, edition) {
  const shimDirectory = mkdtempSync(path.join(tmpdir(), "ticketry-edition-entrypoint-"));
  const sentinel = path.join(shimDirectory, "preparation.log");
  const shim = path.join(shimDirectory, "sh");
  writeFileSync(shim, [
    "#!/bin/sh",
    'if [ "$1" = "scripts/prepare-libghostty.sh" ]; then',
    `  echo "${preparationSentinel}" >> "${sentinel}"`,
    "  exit 0",
    "fi",
    'exec /bin/sh "$@"',
    "",
  ].join("\n"));
  chmodSync(shim, 0o755);
  try {
    const result = spawnSync("bun", ["run", script], {
      cwd: studioRoot,
      encoding: "utf8",
      env: { ...process.env, PATH: `${shimDirectory}:${process.env.PATH}`, TICKETRY_EDITION: edition },
      timeout: 60_000,
    });
    return {
      status: result.status,
      output: `${result.stdout}${result.stderr}`,
      prepared: existsSync(sentinel) ? readFileSync(sentinel, "utf8").trim().split("\n").length : 0,
    };
  } finally {
    rmSync(shimDirectory, { recursive: true, force: true });
  }
}

for (const script of ["desktop:dev", "desktop:build", "release:build"]) {
  test(`${script} refuses an invalid edition before native preparation`, () => {
    const run = runPackageScript(script, "Core");
    assert.notEqual(run.status, 0, run.output);
    assert.match(run.output, /TICKETRY_EDITION must be exactly "pocock" or "core"; received "Core"/);
    assert.equal(run.prepared, 0, `native preparation ran before the edition was refused:\n${run.output}`);
  });
}

for (const hook of ["predesktop:dev", "predesktop:build", "prerelease:build", "pretauri"]) {
  test(`${hook} prepares native libghostty for a valid edition without its own edition log`, () => {
    const run = runPackageScript(hook, "core");
    assert.equal(run.status, 0, run.output);
    assert.equal(run.prepared, 1, run.output);
    assert.doesNotMatch(run.output, /Edition: /);
  });
}
