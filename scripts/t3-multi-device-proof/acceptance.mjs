// Opt-in entry point. Copy this file and the supporting acceptance-*.mjs modules together.
import { createHash } from "node:crypto";
import { readFile, stat } from "node:fs/promises";
import { release } from "node:os";
import { join } from "node:path";
import { cases } from "./acceptance-cases.mjs";
import { boardListeners, profileRoot } from "./acceptance-listener.mjs";
import {
  commitId, digest, matches, preparePackage, Refusal, requireValue, runId, scratchFile, verifyArchive, version,
} from "./acceptance-package.mjs";

const usage = `Usage:
  bun acceptance.mjs list
  bun acceptance.mjs preflight <A|B> <run-uuid> <full-source-commit> <pocock|core> <archive-sha256> <scratch-zip>
  bun acceptance.mjs prepare <preflight.json> <scratch-zip>
  bun acceptance.mjs listener <scratch-root> <app-pid> <off|on>
  bun acceptance.mjs record <provenance.json> <case> <direction> <t3-version|unknown> <route|unknown> <status>...
Routes: lan, tailscale, t3-connect, other, unknown.
Statuses (one per listed check in order): pass, fail, blocked, not-run.`;

const schema = 1;
const statuses = ["pass", "fail", "blocked", "not-run"];
const routes = ["lan", "tailscale", "t3-connect", "other", "unknown"];
const architectures = ["arm64", "x64"];
const files = ["acceptance.mjs", "acceptance-cases.mjs", "acceptance-listener.mjs", "acceptance-package.mjs"];

async function harnessFingerprint() {
  const hash = createHash("sha256");
  for (const name of files) {
    hash.update(name + "\0");
    hash.update(await readFile(new URL(name, import.meta.url)));
    hash.update("\0");
  }
  return hash.digest("hex");
}

function identity({ role, run, sourceCommit, edition, archiveSha256 }) {
  requireValue(role === "A" || role === "B", "Use role A or B");
  requireValue(matches(run, runId), "Use a lowercase v4 run UUID");
  requireValue(matches(sourceCommit, commitId), "Use a full lowercase source commit");
  requireValue(edition === "pocock" || edition === "core", "Use edition pocock or core");
  requireValue(matches(archiveSha256, digest), "Use a lowercase archive SHA-256");
  return { role, run, sourceCommit, edition, archiveSha256 };
}

async function receipt(path) {
  const file = await scratchFile(path, ".json");
  requireValue((await stat(file)).size <= 4096, "Unexpected provenance receipt size");
  const value = JSON.parse(await readFile(file, "utf8"));
  requireValue(value?.schema === schema && ["preflight", "prepared"].includes(value.kind),
    "Expected a preflight or prepared receipt");
  requireValue(value.harnessSha256 === await harnessFingerprint(), "Receipt came from different harness bytes");
  requireValue(architectures.includes(value.arch) && matches(value.darwin, version) && matches(value.bun, version),
    "Unexpected runtime provenance");
  const result = {
    schema, kind: value.kind, ...identity(value), harnessSha256: value.harnessSha256,
    arch: value.arch, darwin: value.darwin, bun: value.bun,
  };
  if (value.kind === "prepared") {
    requireValue(matches(value.appVersion, version) && matches(value.executableSha256, digest),
      "Unexpected staged bundle provenance");
    result.appVersion = value.appVersion;
    result.executableSha256 = value.executableSha256;
  }
  return result;
}

async function preflight(role, run, sourceCommit, edition, archiveSha256, archive) {
  const build = identity({ role, run, sourceCommit, edition, archiveSha256 });
  requireValue(process.platform === "darwin" && architectures.includes(process.arch), "This harness requires macOS");
  await verifyArchive(archive, build.archiveSha256);
  return {
    schema, kind: "preflight", ...build, harnessSha256: await harnessFingerprint(),
    arch: process.arch, darwin: release(), bun: Bun.version,
  };
}

async function record(path, caseId, direction, t3Version, route, outcomes) {
  const entry = cases.find(({ id }) => id === caseId);
  requireValue(entry && entry.directions.includes(direction), "Unknown case or direction (see list)");
  requireValue(t3Version === "unknown" || version.test(t3Version), "Use a T3 Code version or unknown");
  requireValue(routes.includes(route), "Use a listed route or unknown");
  requireValue(outcomes.length === entry.checks.length && outcomes.every((status) => statuses.includes(status)),
    "Supply one listed status for each check (see list)");
  const provenance = await receipt(path);
  requireValue(provenance.kind === "prepared" || !outcomes.some((status) => status === "pass" || status === "fail"),
    "Use the prepared receipt for observed product results");
  return {
    schema, type: "operator-observation", observedAt: new Date().toISOString(), provenance,
    case: entry.id, direction, t3Version, route,
    checks: Object.fromEntries(entry.checks.map((check, index) => [check, outcomes[index]])),
    status: statuses.slice(1).find((status) => outcomes.includes(status)) ?? "pass",
  };
}

async function observeListener(path, pid, expected) {
  requireValue(expected === "off" || expected === "on", "Use expected sharing off or on");
  const root = await profileRoot(path);
  const provenance = await receipt(join(root, "provenance.json"));
  requireValue(provenance.kind === "prepared", "Use the prepared scratch profile");
  const listeners = boardListeners(root, pid);
  const pass = listeners.loopback === (expected === "on" ? 1 : 0) && listeners.other === 0;
  console.log(JSON.stringify({
    schema, type: "process-observation", observedAt: new Date().toISOString(), provenance,
    case: "board-listener", expected, listeners, status: pass ? "pass" : "fail",
  }));
  if (!pass) process.exitCode = 1;
}

const [command, ...args] = process.argv.slice(2);
const [first, second, third, fourth, fifth, ...rest] = args;
try {
  if (command === "list" && args.length === 0) {
    console.log(JSON.stringify(cases, null, 2));
  } else if (command === "preflight" && args.length === 6) {
    console.log(JSON.stringify(await preflight(...args)));
  } else if (command === "prepare" && args.length === 2) {
    const checked = await receipt(first);
    requireValue(checked.kind === "preflight", "Prepare requires a preflight receipt");
    requireValue(checked.arch === process.arch && checked.darwin === release() && checked.bun === Bun.version,
      "Run preflight on this runtime before preparing the package");
    console.log(await preparePackage(second, checked));
  } else if (command === "listener" && args.length === 3) {
    await observeListener(first, second, third);
  } else if (command === "record" && args.length > 5) {
    console.log(JSON.stringify(await record(first, second, third, fourth, fifth, rest)));
  } else {
    console.error(usage);
    process.exitCode = 2;
  }
} catch (error) {
  // Do not print subprocess output, JSON parse errors, or paths from system errors.
  console.error(error instanceof Refusal ? error.message : "Could not read or stage the scratch input");
  process.exitCode = 1;
}
