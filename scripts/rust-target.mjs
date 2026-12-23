#!/usr/bin/env node

import { execFileSync, spawnSync } from "node:child_process";
import { closeSync, constants, existsSync, lstatSync, openSync, readdirSync, realpathSync, rmSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const repositoryRoot = path.resolve(fileURLToPath(new URL("..", import.meta.url)));
const defaultLimitGb = 20;
// Cargo's intermediate output. Final binaries and app bundles sit beside these
// directories and are kept. Fingerprints go first: without them Cargo rebuilds,
// so an interrupted prune cannot leave half-deleted output that looks fresh.
const intermediateDirectories = [".fingerprint", "deps", "build", "incremental", "examples"];
const buildTools = /^(cargo|cargo-.*|rustc|rustdoc)$/;
// Darwin's open(2) flag for taking flock(2)'s exclusive lock, which Cargo uses.
const O_EXLOCK = 0x20;

const usage = `Usage: bun run target:size | bun run target:prune [--limit-gb N] [--force]

target:size reports how big Cargo's target directory is. target:prune deletes
its intermediate build output when it is over the limit (default ${defaultLimitGb} GB), and
keeps the built binaries and app bundles. The next build starts from scratch.

  --limit-gb N  Prune above N gigabytes
  --force       Prune whatever the size`;

export function parseArguments(args) {
  const [command, ...rest] = args;
  if (command !== "size" && command !== "prune") throw new Error(usage);
  const options = { command, limitGb: defaultLimitGb, force: false };
  while (rest.length > 0) {
    const option = rest.shift();
    if (option === "--force" && command === "prune") options.force = true;
    else if (option === "--limit-gb") {
      const value = rest.shift();
      options.limitGb = Number(value);
      if (!value?.trim() || !Number.isFinite(options.limitGb) || options.limitGb < 0) {
        throw new Error("--limit-gb needs a number of gigabytes");
      }
    } else throw new Error(`Unknown option ${option}\n\n${usage}`);
  }
  return options;
}

const isDirectory = (entry) => lstatSync(entry, { throwIfNoEntry: false })?.isDirectory() ?? false;

/** Cargo's profile directories: `target/debug`, `target/<triple>/release`, … */
export function profileDirectories(target) {
  if (!isDirectory(target)) return [];
  const children = (directory) => readdirSync(directory)
    .map((name) => path.join(directory, name))
    .filter(isDirectory);
  return children(target)
    .flatMap((directory) => [directory, ...children(directory)])
    .filter((directory) => existsSync(path.join(directory, ".cargo-lock")));
}

export function intermediateOutput(target) {
  return profileDirectories(target)
    .flatMap((profile) => intermediateDirectories.map((name) => path.join(profile, name)))
    .filter(isDirectory);
}

/** Disk use in bytes; `du` counts Cargo's hard-linked files once. */
export function sizeInBytes(directory) {
  if (!existsSync(directory)) return 0;
  // `du` exits non-zero when a build removes a file mid-walk but still totals.
  const { stdout } = spawnSync("du", ["-sk", directory], { encoding: "utf8" });
  const kilobytes = Number.parseInt(stdout, 10);
  if (!Number.isFinite(kilobytes)) throw new Error(`Could not measure ${directory}`);
  return kilobytes * 1024;
}

const isInside = (file, directory) => file === directory || file.startsWith(`${directory}${path.sep}`);

/**
 * Cargo processes working in the repository, and programs running from the
 * target directory. Cargo drops its lock before it runs tests or programs, so
 * the lock alone does not show these.
 */
export function processesUsing(target, { root = repositoryRoot, run = spawnSync } = {}) {
  const { stdout, error } = run(
    "lsof", ["-w", "-a", "-u", String(process.getuid()), "-d", "cwd,txt", "-F", "pcfn"],
    { encoding: "utf8", maxBuffer: 256 * 1024 * 1024 },
  );
  if (error) throw new Error(`Could not check for running builds: ${error.message}`);
  const processes = [];
  let descriptor;
  for (const line of stdout.split("\n")) {
    const value = line.slice(1);
    if (line[0] === "p") processes.push({ pid: Number(value) });
    else if (line[0] === "c") processes.at(-1).name = value;
    else if (line[0] === "f") descriptor = value;
    // The first `txt` entry is the executable; later ones are its libraries.
    else if (line[0] === "n") processes.at(-1)[descriptor] ??= value;
  }
  // lsof exits 1 for harmless reasons, so judge it by whether it saw this process.
  if (!processes.some(({ pid }) => pid === process.pid)) {
    throw new Error("Could not check for running builds: lsof returned no usable process list");
  }
  return processes
    .filter(({ name, cwd, txt }) => (txt && isInside(txt, target))
      || (buildTools.test(name) && cwd && (isInside(cwd, root) || isInside(cwd, target))))
    .map(({ pid, name }) => `pid ${pid} (${name})`);
}

/**
 * Holds Cargo's own build locks while `action` runs, so a build started
 * meanwhile waits instead of compiling into directories being deleted.
 */
export function withCargoLocks(target, action) {
  const locks = [];
  try {
    for (const profile of profileDirectories(target)) {
      const lock = path.join(profile, ".cargo-lock");
      try {
        locks.push(openSync(lock, constants.O_RDWR | constants.O_NONBLOCK | O_EXLOCK));
      } catch (error) {
        if (error.code !== "EAGAIN") throw error;
        throw new Error(`${target} is in use by a Cargo build. Try again when it has finished.`);
      }
    }
    return action();
  } finally {
    for (const lock of locks) closeSync(lock);
  }
}

const gigabytes = (bytes) => `${(bytes / 1e9).toFixed(1)} GB`;

export function runTargetCommand(options, target, { log = console.log, inUse = processesUsing, measure = sizeInBytes } = {}) {
  const before = measure(target);
  if (options.command === "size") {
    log(`${gigabytes(before)} in ${target} (prune limit ${options.limitGb} GB)`);
    return;
  }
  if (!options.force && before <= options.limitGb * 1e9) {
    log(`${gigabytes(before)} in ${target}: under the ${options.limitGb} GB limit, nothing pruned`);
    return;
  }
  if (process.platform !== "darwin") throw new Error("target:prune supports macOS only; use `cargo clean` instead.");
  withCargoLocks(target, () => {
    const holders = inUse(target);
    if (holders.length > 0) {
      throw new Error(`${target} is in use by ${holders.join(", ")}. Try again when it has finished.`);
    }
    for (const directory of intermediateOutput(target)) rmSync(directory, { recursive: true, force: true });
  });
  log(`Pruned ${target} from ${gigabytes(before)} to ${gigabytes(measure(target))}`);
}

/** The directory Cargo itself would use, honouring CARGO_TARGET_DIR and config. */
export function cargoTargetDirectory(run = execFileSync) {
  const metadata = run("cargo", [
    "metadata", "--no-deps", "--offline", "--format-version", "1",
    "--manifest-path", path.join(repositoryRoot, "studio", "src-tauri", "Cargo.toml"),
  ], { encoding: "utf8", cwd: repositoryRoot, maxBuffer: 64 * 1024 * 1024 });
  const target = JSON.parse(metadata).target_directory;
  // Follow a target directory that is itself a link; links inside it are not followed.
  return existsSync(target) ? realpathSync(target) : target;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    runTargetCommand(parseArguments(process.argv.slice(2)), cargoTargetDirectory());
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
