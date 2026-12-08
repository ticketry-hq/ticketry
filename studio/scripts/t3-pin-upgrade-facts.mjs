// The pure parts of the T3 pin upgrade (D-49): SHA256SUMS, the pin JSON,
// the --inspect-only carry-over, the step-6 skip detector, the mobile facts
// and the PHONE_APP_PIN rewrite, the scratch-only guards, the sidecar 0C
// reuses and the files the script writes into its scratch folder.
// t3-pin-upgrade.mjs does the I/O.

import fs from "node:fs";
import path from "node:path";

export const RELEASES = "https://github.com/pingdotgg/t3code/releases/download";
export const PLATFORM = "darwin-arm64";
export const SCRATCH_PORTS = [47337, 47338, 47339];

/** The asset, its URL, its root folder and the checksum list for a version. */
export function releaseFor(version, platform = PLATFORM) {
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`not a release version: ${version}`);
  const name = `t3-${version}-${platform}.tar.gz`;
  return {
    name,
    url: `${RELEASES}/v${version}/${name}`,
    sumsUrl: `${RELEASES}/v${version}/SHA256SUMS`,
    root: `t3-${version}-${platform}`,
  };
}

/** `<sha256>  <name>` (or `*<name>`) lines into a Map; any other line throws. */
export function parseSha256Sums(text) {
  const sums = new Map();
  for (const line of text.split("\n")) {
    if (line.trim() === "") continue;
    const match = /^([0-9a-fA-F]{64}) [ *](.+)$/.exec(line.trimEnd());
    if (!match) throw new Error(`malformed SHA256SUMS line: ${line}`);
    if (sums.has(match[2])) throw new Error(`duplicate SHA256SUMS entry: ${match[2]}`);
    sums.set(match[2], match[1].toLowerCase());
  }
  return sums;
}

/**
 * The pin file text, keys in config/t3-pin.json's order, two-space indent,
 * trailing newline. `inspected` is t3-pin-inspect's JSON.
 */
export function pinJson({ version, commit, provenanceCommit, protocol, migration, platform = PLATFORM, inspected, teamId }) {
  const release = releaseFor(version, platform);
  if (inspected.root !== release.root) throw new Error(`root ${inspected.root} is not ${release.root}`);
  const pin = {
    schema: 1,
    version,
    commit,
    provenanceCommit,
    protocol,
    migration,
    platform,
    asset: { name: release.name, url: release.url, bytes: inspected.bytes, sha256: inspected.sha256 },
    tree: {
      root: inspected.root,
      files: inspected.files,
      directories: inspected.directories,
      bytes: inspected.treeBytes,
      digest: inspected.digest,
      executable: "t3",
      executableSha256: inspected.executableSha256,
    },
    signing: { teamId },
  };
  return `${JSON.stringify(pin, null, 2)}\n`;
}

/** --inspect-only: asset, tree and signing derived; the rest carried over. */
export function carriedOverPin(committed, version, inspected, teamId) {
  return pinJson({
    version,
    commit: committed.commit,
    provenanceCommit: committed.provenanceCommit,
    protocol: committed.protocol,
    migration: committed.migration,
    platform: committed.platform,
    inspected,
    teamId,
  });
}

/** codesign -dv --entitlements - output: team id, hardened runtime, entitlements. */
export function parseCodesign(output) {
  const team = /^TeamIdentifier=(.+)$/m.exec(output)?.[1]?.trim();
  const flags = /^CodeDirectory .*flags=0x[0-9a-f]+\(([^)]*)\)/m.exec(output)?.[1] ?? "";
  const entitlements = [...output.matchAll(/\[Key\] (\S+)/g)].map((m) => m[1]).sort();
  return { teamId: team ?? null, hardenedRuntime: flags.split(",").includes("runtime"), entitlements };
}

/**
 * Why a step-6 run proves nothing, or [] when it ran: a SKIPPED line, a run
 * whose test binaries passed 0 in total (or without its `passLine`), a missing variable, or a missing or empty evidence file.
 */
export function skipReasons({ output = "", variables = {}, required = [], evidence, passLine } = {}) {
  const reasons = [];
  if (/\bskipped\b/i.test(output)) reasons.push("a SKIPPED line");
  const passed = [...output.matchAll(/\b(\d+) passed\b/g)].reduce((sum, m) => sum + Number(m[1]), 0);
  if (passLine ? !passLine.test(output) : passed === 0) reasons.push("a run with 0 passed");
  for (const name of required) if (!variables[name]) reasons.push(`missing variable ${name}`);
  if (evidence !== undefined && !evidence?.trim()) reasons.push("a missing or empty evidence file");
  return reasons;
}

/**
 * The phone app's facts at a tag: the app version from app.config.ts and the
 * orchestration protocol it checks. compatibility.ts either defines
 * ORCHESTRATION_PROTOCOL_VERSION or uses the one in the contracts package's
 * environment.ts. Anything missing throws rather than guessing.
 */
export function mobileFacts({ appConfig, compatibility, contracts }) {
  const appVersion = /\bversion:\s*["']([^"']+)["']/.exec(appConfig)?.[1];
  if (!appVersion) throw new Error("step 5: no version in apps/mobile/app.config.ts");
  if (!/\bORCHESTRATION_PROTOCOL_VERSION\b/.test(compatibility)) {
    throw new Error("step 5: compatibility.ts no longer checks ORCHESTRATION_PROTOCOL_VERSION");
  }
  const defined = /\bORCHESTRATION_PROTOCOL_VERSION\s*=\s*(\d+)\b/;
  const value = defined.exec(compatibility)?.[1] ?? defined.exec(contracts)?.[1];
  if (value === undefined) throw new Error("step 5: ORCHESTRATION_PROTOCOL_VERSION is not a number");
  return { appVersion, protocol: Number(value) };
}

/** phone_app_pin.rs with only its values and its source's tag changed; each must occur once. */
export function rewritePhoneAppPin(source, { server, protocol, appVersion }) {
  if (!/^\d+\.\d+\.\d+$/.test(server)) throw new Error(`not a release version: ${server}`);
  if (!Number.isInteger(protocol)) throw new Error(`not a protocol: ${protocol}`);
  if (typeof appVersion !== "string" || !/^[\w.+-]+$/.test(appVersion)) throw new Error(`not an app version: ${appVersion}`);
  const fields = [
    [/(checked_for_server: )"[^"]*"/g, `$1"${server}"`],
    [/(\n    protocol: )\d+(,)/g, `$1${protocol}$2`],
    [/(app_version_in_source: )"[^"]*"/g, `$1"${appVersion}"`],
    [/(source: "t3code v)[^:]+(: apps\/mobile\/app\.config\.ts)(?::\d+)?/g, `$1${server}$2`],
  ];
  return fields.reduce((text, [pattern, replacement]) => {
    const found = text.match(pattern)?.length ?? 0;
    if (found !== 1) throw new Error(`phone_app_pin.rs: expected one ${pattern}, found ${found}`);
    return text.replace(pattern, replacement);
  }, source);
}

/** Throws for a product data directory, a T3 home or a port outside the scratch range. */
export function refuseProductPaths({ dataDir, port, home }) {
  const resolved = path.resolve(dataDir);
  const forbidden = [
    path.join(home, ".config", "ticketry"),
    path.join(home, ".t3"),
    path.join(home, "Library", "Application Support"),
  ];
  for (const root of forbidden) {
    if (resolved === root || resolved.startsWith(`${root}${path.sep}`) || resolved.startsWith(`${root}-`)) {
      throw new Error(`refusing ${resolved}: the upgrade runs only on a scratch data directory`);
    }
  }
  if (!SCRATCH_PORTS.includes(port)) throw new Error(`refusing port ${port}: use one of ${SCRATCH_PORTS.join(", ")}`);
  return resolved;
}

/** A `t3` wrapper that refuses any T3 home outside `scratch`. */
export function guardedWrapper(executable, scratch) {
  const quote = (value) => `'${value.replaceAll("'", `'\\''`)}'`;
  return [
    "#!/bin/sh",
    `scratch=${quote(scratch)}`,
    'case "$T3CODE_HOME" in "$scratch"/*) ;; *) echo "t3 wrapper: T3CODE_HOME outside the scratch folder" >&2; exit 64 ;; esac',
    'for argument in "$@"; do case "$argument" in "$HOME"/.t3*) echo "t3 wrapper: refusing ~/.t3" >&2; exit 64 ;; esac; done',
    `exec ${quote(executable)} "$@"`,
    "",
  ].join("\n");
}

/** The T3 home of the sidecar 0A and 0B leave on the port (host_config.rs `t3_home`). */
export function sidecarHome(dataDir) {
  return path.join(dataDir, "chat-host", "t3-home");
}

/** The two run threads 0B launched, from its `launch-pair` evidence row (the last one). */
export function threadsFromEvidence(text) {
  const rows = (text ?? "").split("\n").filter((line) => line.trim()).map((line) => JSON.parse(line));
  const threads = rows.filter((row) => row.check === "launch-pair").at(-1)?.detail?.threads;
  if (!Array.isArray(threads) || threads.length !== 2 || !threads.every((id) => typeof id === "string" && id)) {
    throw new Error("0C: the G1 evidence names no launch pair; pass --threads <id>,<id>");
  }
  return threads;
}

/** Runs `action`; when it throws, puts every file in `files` back as it was. */
export async function restoringOnFailure(files, action) {
  const saved = files.map((file) => [file, fs.readFileSync(file)]);
  try {
    return await action();
  } catch (error) {
    for (const [file, bytes] of saved) fs.writeFileSync(file, bytes);
    throw error;
  }
}

/** The development endpoint file 0C reads (dev_endpoint.rs's fields; run id → thread). */
export function endpointFile({ origin, environmentId, threads, bearerTokenFile, pairingCommand }) {
  if (threads.length !== 2) throw new Error("--threads names exactly two threads");
  const named = Object.fromEntries(threads.map((id, index) => [`run-${index + 1}`, id]));
  return `${JSON.stringify({ origin, environmentId, threads: named, bearerTokenFile, pairingCommand }, null, 2)}\n`;
}
