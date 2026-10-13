import path from "node:path";

import {
  editionFeatureArguments,
  resolveEditionBuild,
} from "../edition-build-policy.mjs";

/**
 * Edition plan for every profiling build.
 *
 * The profiling frontend inherits the shared Vite edition policy, so the
 * adapter and the desktop host must compile the same edition or a core bundle
 * would render Plan and parallel controls against a Pocock runtime that
 * refuses them. The edition is resolved once, before anything compiles, and
 * every plan here forwards its environment and Cargo features.
 */
export function resolveProfilingEdition(environment = process.env) {
  return resolveEditionBuild(environment);
}

/**
 * The edition a run actually measured. With --allow-stale-build that is the
 * prepared artifacts' edition, which may differ from the one requested, and
 * labeling it otherwise would let perf:compare match it against other runs.
 */
export function measuredEdition(preparation) {
  return preparation?.edition?.edition ?? null;
}

/** The edition provenance recorded with prepared and desktop artifacts. */
export function editionProvenance(editionBuild) {
  return {
    edition: editionBuild.edition,
    source: editionBuild.source,
    cargoFeatures: [...editionBuild.cargoFeatures],
  };
}

export function planAdapterBuild(editionBuild, profile) {
  const args = [
    "build",
    "--locked",
    "--manifest-path",
    path.join("studio", "src-tauri", "Cargo.toml"),
    "-p",
    "ticketry-dev-tools",
    "--bin",
    "ticketry_graphql_adapter",
    ...editionFeatureArguments(editionBuild),
  ];
  if (profile === "release") args.push("--release");
  return { command: "cargo", args, environment: editionBuild.environment };
}

export function planFrontendBuild(editionBuild) {
  return {
    command: "bun",
    args: ["run", "vite", "build", "--config", "vite.performance.config.ts"],
    environment: editionBuild.environment,
  };
}

/** Refuse profiling over a frontend and adapter prepared for another edition. */
export function assertPreparedEdition(editionBuild, preparation) {
  const prepared = preparation?.edition?.edition;
  if (!prepared) {
    throw new Error(
      "the profiling frontend has no recorded edition. Run "
      + "bun run --cwd studio perf:prepare first.",
    );
  }
  if (prepared !== editionBuild.edition) {
    throw new Error(
      `the profiling frontend was prepared for the ${prepared} edition, not `
      + `${editionBuild.edition}. Rerun perf:prepare with the same TICKETRY_EDITION.`,
    );
  }
}

/**
 * Build the test-only desktop host over the prepared, source-mapped frontend.
 * `beforeBuildCommand` is cleared so this never rebuilds and overwrites
 * `studio/dist`, which another workflow may own. A frontend prepared for a
 * different edition is refused rather than embedded.
 */
export function planDesktopArtifactBuild(editionBuild, preparation) {
  assertPreparedEdition(editionBuild, preparation);
  const features = editionFeatureArguments(editionBuild, ["desktop-acceptance"]);
  return {
    description: `tauri --debug ${features.join(" ")} over dist-performance`,
    command: "bun",
    args: [
      "run",
      "tauri",
      "build",
      "--debug",
      "--no-bundle",
      ...features,
      "--config",
      JSON.stringify({
        build: { beforeBuildCommand: "", frontendDist: "../dist-performance" },
      }),
    ],
    environment: editionBuild.environment,
  };
}

/**
 * Decide whether a recorded desktop host may be reused by `--skip-build`. The
 * binary path is shared with other workflows, so a host rebuilt outside
 * profiling, or recorded for another edition, is never silently reused.
 */
export function assessDesktopBuild(record, { edition, preparedAt, binary, exists, stat }) {
  const reasons = [];
  if (!record) {
    reasons.push("no profiling desktop host was recorded");
    return { current: false, reasons };
  }
  if (record.edition !== edition) {
    reasons.push(
      `the desktop host was built for the ${record.edition} edition, not ${edition}`,
    );
  }
  if (record.preparedAt !== preparedAt) {
    reasons.push("the desktop host embeds an earlier perf:prepare frontend");
  }
  if (!exists(binary)) {
    reasons.push(`the desktop host ${binary} is missing`);
  } else if (stat(binary).mtimeMs > record.builtAtMs + 1) {
    reasons.push("the desktop host was rebuilt after profiling recorded it");
  }
  return { current: reasons.length === 0, reasons };
}
