import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";

const execFileAsync = promisify(execFile);
const tauriRoot = fileURLToPath(new URL("../src-tauri", import.meta.url));

// Cargo does not run tests in build-script modules.
test("the staged libghostty resource stamp follows its inputs", async () => {
  const directory = await mkdtemp(path.join(os.tmpdir(), "ticketry-ghostty-stamp-"));
  const binary = path.join(directory, "tests");
  try {
    await execFileAsync("rustc", [
      "--edition=2021", "--test", path.join(tauriRoot, "ghostty_resource_stamp.rs"), "-o", binary,
    ]);
    await execFileAsync(binary);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test("the build script stamps the resources only after copying all of them", async () => {
  const build = await readFile(path.join(tauriRoot, "build.rs"), "utf8");
  const staging = build.slice(build.indexOf("fn stage_unbundled_ghostty_resources"));
  const removed = staging.indexOf("fs::remove_file(&stamp_file)");
  const copied = staging.indexOf("copy_directory(&vendor");
  const written = staging.indexOf("fs::write(&stamp_file");
  assert.ok(removed > 0 && removed < copied && copied < written);
});
