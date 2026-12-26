import { execFile } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";

const execFileAsync = promisify(execFile);
const tauriRoot = fileURLToPath(new URL("../src-tauri", import.meta.url));

// Cargo does not run tests in build-script modules.
test("libghostty resources are staged once and repaired when they differ", async () => {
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
