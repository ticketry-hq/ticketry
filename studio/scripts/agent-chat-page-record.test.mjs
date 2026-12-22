import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";

import { AGENT_CHAT_PAGE_RECORD } from "./agent-chat-page-record.mjs";

const execFileAsync = promisify(execFile);
const studioRoot = fileURLToPath(new URL("..", import.meta.url));
const pageMatchSource = path.join(studioRoot, "src-tauri", "agent_chat_page_match.rs");

async function inTemporaryDirectory(run) {
  const directory = await mkdtemp(path.join(os.tmpdir(), "ticketry-agent-chat-page-"));
  try {
    await run(directory);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
}

test("the Rust build boundary refuses a page and shell that disagree about chat", async () => {
  await inTemporaryDirectory(async (directory) => {
    const binary = path.join(directory, "tests");
    await execFileAsync("rustc", ["--edition=2021", "--test", pageMatchSource, "-o", binary]);
    await execFileAsync(binary);
  });
});

test("the Rust build boundary reads the record the page build writes", async () => {
  assert.match(
    await readFile(pageMatchSource, "utf8"),
    new RegExp(`PAGE_RECORD: &str = "${AGENT_CHAT_PAGE_RECORD}"`),
  );
});

// Builds one small module through the real Vite configuration, then compares
// the record with the gate as it was compiled into that module.
const buildGate = `
import { build } from "vite";
import path from "node:path";
import { pathToFileURL } from "node:url";
const [output] = process.argv.slice(1);
await build({
  logLevel: "silent",
  build: {
    outDir: output, emptyOutDir: true,
    lib: {
      entry: path.resolve("src/features/agent-chat/chatTabGate.ts"),
      formats: ["es"], fileName: () => "gate.mjs",
    },
  },
});
const { chatAvailable } = await import(pathToFileURL(path.join(output, "gate.mjs")));
console.log(chatAvailable() ? "on" : "off");
`;

for (const { flag, expected } of [
  { flag: "1", expected: "on" },
  { flag: undefined, expected: "off" },
  { flag: "0", expected: "off" },
]) {
  test(`a production page built with VITE_TICKETRY_AGENT_CHAT ${flag ?? "unset"} records chat ${expected}`, async () => {
    await inTemporaryDirectory(async (directory) => {
      const environment = { ...process.env };
      delete environment.VITE_TICKETRY_AGENT_CHAT;
      delete environment.NODE_ENV;
      if (flag !== undefined) environment.VITE_TICKETRY_AGENT_CHAT = flag;
      const { stdout } = await execFileAsync(
        process.execPath,
        ["--input-type=module", "-e", buildGate, directory],
        { cwd: studioRoot, env: environment },
      );
      const record = (await readFile(path.join(directory, AGENT_CHAT_PAGE_RECORD), "utf8")).trim();
      assert.equal(record, expected);
      assert.equal(stdout.trim().split("\n").at(-1), record);
    });
  });
}
