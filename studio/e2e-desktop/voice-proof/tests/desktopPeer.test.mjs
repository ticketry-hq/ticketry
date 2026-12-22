import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import { join } from "node:path";
import { privateExecutable } from "../desktopPeer.mjs";

test("a rebuild in the shared target folder cannot replace the running proof app", () => {
  const root = fs.mkdtempSync(join(os.tmpdir(), "voice-peer-"));
  try {
    const built = join(root, "ticketry");
    fs.writeFileSync(built, "first build", { mode: 0o755 });
    fs.writeFileSync(join(root, "ticketry-hook"), "hook", { mode: 0o755 });
    const launched = privateExecutable(built, join(root, "app"));
    fs.writeFileSync(built, "relinked by another session");
    assert.notEqual(launched, built);
    assert.equal(fs.readFileSync(launched, "utf8"), "first build");
    assert.ok(fs.statSync(launched).mode & 0o100);
    assert.ok(fs.existsSync(join(root, "app", "ticketry-hook")));
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
