import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { access, copyFile, lstat, mkdir, mkdtemp, realpath, rm, unlink, writeFile } from "node:fs/promises";
import { extname, join, resolve } from "node:path";

export const commitId = /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/;
export const digest = /^[0-9a-f]{64}$/;
export const runId = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
export const version = /^[0-9]{1,6}(?:\.[0-9]{1,6}){1,3}$/;

export function matches(value, pattern) {
  return typeof value === "string" && pattern.test(value);
}

export class Refusal extends Error {}

export function requireValue(condition, message) {
  if (!condition) throw new Refusal(message);
}

export async function scratchFile(path, extension) {
  const location = `Use a regular ${extension} file in scratch under /private/tmp`;
  const absolute = resolve(path);
  requireValue(absolute.startsWith("/private/tmp/") && extname(absolute) === extension, location);
  // Check the canonical location too, including paths through symlinked parents.
  const resolved = await realpath(absolute);
  requireValue(resolved.startsWith("/private/tmp/") && extname(resolved) === extension &&
    (await lstat(absolute)).isFile(), location);
  return resolved;
}

export async function hashFile(path) {
  const hash = createHash("sha256");
  for await (const chunk of createReadStream(path)) hash.update(chunk);
  return hash.digest("hex");
}

export async function verifyArchive(path, expectedSha256) {
  const archive = await scratchFile(path, ".zip");
  requireValue(await hashFile(archive) === expectedSha256, "Ticketry archive SHA-256 mismatch");
  return archive;
}

function macTool(root, executable, args) {
  const result = Bun.spawnSync([executable, ...args], {
    cwd: root, env: { PATH: "/usr/bin:/bin", HOME: root, TMPDIR: root },
    stdin: "ignore", stdout: "pipe", stderr: "ignore",
  });
  requireValue(result.exitCode === 0, "Could not unpack or read the staged Ticketry bundle");
  return result.stdout.toString().trim();
}

export async function preparePackage(archive, receipt) {
  const input = await verifyArchive(archive, receipt.archiveSha256);
  const root = await mkdtemp("/private/tmp/cdn3623.");
  try {
    const copy = join(root, "Ticketry.zip");
    await copyFile(input, copy);
    await verifyArchive(copy, receipt.archiveSha256);
    macTool(root, "/usr/bin/ditto", ["-x", "-k", copy, root]);
    await unlink(copy);
    const contents = join(root, "Ticketry.app", "Contents");
    const binary = join(contents, "MacOS", "ticketry");
    const plist = join(contents, "Info.plist");
    for (const path of [binary, plist]) {
      requireValue(await realpath(path) === path && (await lstat(path)).isFile(),
        "Expected regular files inside the staged Ticketry.app bundle");
    }
    await access(binary, 1);
    const plistValue = (key) => macTool(root, "/usr/bin/plutil", ["-extract", key, "raw", "-o", "-", plist]);
    requireValue(plistValue("CFBundleExecutable") === "ticketry", "Unexpected Ticketry app executable");
    const appVersion = plistValue("CFBundleShortVersionString");
    requireValue(version.test(appVersion), "Unexpected Ticketry app version");

    for (const directory of ["data", "home", "runtime", "tmux"]) {
      await mkdir(join(root, directory), { mode: 0o700 });
    }
    const prepared = { ...receipt, kind: "prepared", appVersion, executableSha256: await hashFile(binary) };
    await writeFile(join(root, "provenance.json"), JSON.stringify(prepared) + "\n", { mode: 0o600, flag: "wx" });
    return root;
  } catch (error) {
    await rm(root, { recursive: true, force: true });
    throw error;
  }
}
