import assert from "node:assert/strict";
import { mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  ReleaseManifestError,
  bundleArtifacts,
  macosTauriBuildEnvironment,
  macosTauriSigningConfig,
  hookRunnerBuild,
  parseArguments,
  releaseMetadata,
  selectTargets,
  stageTarget,
  tauriBuildArguments,
  validateComponentVersions,
  validateLatestJson,
  validateMacOSReleaseEnvironment,
  validateManifest,
  validateReleaseInputs,
  verifyMacOSBundle,
} from "./release-build.mjs";

const studioRoot = fileURLToPath(new URL("..", import.meta.url));
const manifest = JSON.parse(
  await readFile(path.join(studioRoot, "release", "manifest.v1.json"), "utf8"),
);

function latestJson(overrides = {}) {
  return {
    version: manifest.release_version,
    notes: "Security and reliability fixes.",
    pub_date: "2026-08-31T12:00:00Z",
    platforms: {
      "darwin-aarch64": {
        signature: "signed updater payload",
        url: "https://github.com/ticketry-hq/ticketry-updates/releases/download/v0.2.0/Ticketry.app.tar.gz",
      },
    },
    ...overrides,
  };
}

test("the release leaves native crash reporting to macOS", () => {
  assert.equal(manifest.release_version, "0.2.0");
  assert.deepEqual(Object.keys(manifest.artifacts).sort(), [
    "frontend", "runtime_resources", "tauri", "updater",
  ]);
  // CODING-1487 — the retired WASM renderer produced the only build artifact
  // the frontend step could not make on its own; nothing in the manifest may
  // demand it back.
  assert.equal(JSON.stringify(manifest).includes("ghostty-vt"), false);
  // CODING-1486 — native libghostty ships as a default Cargo feature, so the
  // release command needs no flag but must never opt out of default features.
  assert.equal(manifest.artifacts.tauri.command.includes("--no-default-features"), false);
  const withoutDefaultFeatures = structuredClone(manifest);
  withoutDefaultFeatures.artifacts.tauri.command.push("--no-default-features");
  assert.throws(
    () => validateManifest(withoutDefaultFeatures),
    /must not disable default features/,
  );
  assert.equal(JSON.stringify(manifest).includes("python"), false);
  assert.equal(JSON.stringify(manifest).includes("sidecar"), false);
  assert.doesNotThrow(() => validateManifest(manifest));
});

test("the shipping Cargo package builds one binary and no developer tools", async () => {
  const cargoToml = await readFile(path.join(studioRoot, "src-tauri", "Cargo.toml"), "utf8");
  assert.match(cargoToml, /autobins = false/);
  // The developer command line is its own package now, so the release package
  // cannot build it by accident: `ticketry` is the only [[bin]] it declares.
  assert.deepEqual(cargoToml.match(/^\[\[bin\]\]\nname = "[^"]+"$/gm), [
    '[[bin]]\nname = "ticketry"',
  ]);
  assert.equal(cargoToml.includes("verify_slice6_copy"), false);

  const devToolsToml = await readFile(
    path.join(
      studioRoot,
      "src-tauri",
      "crates",
      "app",
      "ticketry-dev-tools",
      "Cargo.toml",
    ),
    "utf8",
  );
  assert.match(devToolsToml, /name = "verify_slice6_copy"/);
  assert.match(devToolsToml, /publish = false/);
});

test("the release builds the target-specific hook runner expected by Tauri", () => {
  const build = hookRunnerBuild(manifest.targets[0], "/repository/studio");
  assert.equal(build.command, "cargo");
  assert.deepEqual(build.args, [
    "build",
    "--locked",
    "--manifest-path",
    "/repository/studio/src-tauri/Cargo.toml",
    "-p",
    "ticketry-hook",
    "--bin",
    "ticketry-hook",
    "--release",
    "--target",
    "aarch64-apple-darwin",
  ]);
  assert.equal(
    build.builtOutput,
    "/repository/studio/src-tauri/target/aarch64-apple-darwin/release/ticketry-hook",
  );
  assert.equal(
    build.output,
    "/repository/studio/src-tauri/binaries/ticketry-hook-aarch64-apple-darwin",
  );
});

test("manifest validation requires Rust runtime and release policy declarations", () => {
  const withoutFrontendOutputs = structuredClone(manifest);
  withoutFrontendOutputs.artifacts.frontend.required_outputs = [];
  assert.throws(
    () => validateManifest(withoutFrontendOutputs),
    /artifacts\.frontend\.required_outputs/,
  );
  const withoutArchitecture = structuredClone(manifest);
  delete withoutArchitecture.targets[0].build_architecture;
  assert.throws(() => validateManifest(withoutArchitecture), ReleaseManifestError);
  const mismatchedVersion = structuredClone(manifest);
  mismatchedVersion.targets[0].compatibility.app_version = "0.1.0";
  assert.throws(() => validateManifest(mismatchedVersion), /app_version must match/);
  const unsignedPolicy = structuredClone(manifest);
  unsignedPolicy.release_policy.macos.notarization.required = false;
  assert.throws(() => validateManifest(unsignedPolicy), /must require macOS notarization/);
});

test("manifest validation requires updater artifact declarations", () => {
  const withoutUpdater = structuredClone(manifest);
  delete withoutUpdater.artifacts.updater;
  assert.throws(() => validateManifest(withoutUpdater), /artifacts\.updater/);
});

test("manifest validation requires the Tauri macOS updater archive suffix", () => {
  const wrongArchive = structuredClone(manifest);
  wrongArchive.artifacts.updater.archive_suffix = ".zip";
  assert.throws(() => validateManifest(wrongArchive), /archive_suffix must be \.app\.tar\.gz/);
});

test("manifest validation requires the updater signature to match the archive suffix", () => {
  const wrongSignature = structuredClone(manifest);
  wrongSignature.artifacts.updater.signature_suffix = ".sig";
  assert.throws(
    () => validateManifest(wrongSignature),
    /signature_suffix must be \.app\.tar\.gz\.sig/,
  );
});

test("manifest validation requires latest.json in Tauri static JSON format", () => {
  const wrongLatestManifest = structuredClone(manifest);
  wrongLatestManifest.artifacts.updater.latest_manifest.filename = "update.json";
  assert.throws(() => validateManifest(wrongLatestManifest), /latest_manifest\.filename must be latest\.json/);
});

test("manifest validation rejects unsigned updater artifact policy", () => {
  const unsignedUpdater = structuredClone(manifest);
  unsignedUpdater.artifacts.updater.archive_policy.signed = false;
  assert.throws(() => validateManifest(unsignedUpdater), /must require signed and notarized updater archives/);
});

test("manifest validation requires the configured public stable update feed", () => {
  const withoutFeedUrl = structuredClone(manifest);
  delete withoutFeedUrl.release_policy.update.feed.latest_url;
  assert.throws(() => validateManifest(withoutFeedUrl), /release policy update feed latest URL/);
});

test("manifest validation binds the Tauri updater signing environment", () => {
  const wrongSigningEnvironment = structuredClone(manifest);
  wrongSigningEnvironment.artifacts.updater.signing.private_key_environment = "PRIVATE_KEY";
  assert.throws(
    () => validateManifest(wrongSigningEnvironment),
    /private_key_environment must be TAURI_SIGNING_PRIVATE_KEY/,
  );
});

test("latest.json requires non-empty release notes", () => {
  assert.throws(() => validateLatestJson(manifest, latestJson({ notes: "  " })), /non-empty notes/);
});

test("target selection and component versions are exact", () => {
  assert.deepEqual(selectTargets(manifest, "all").map(({ id }) => id), ["macos-aarch64"]);
  assert.throws(() => selectTargets(manifest, "macos-x86_64"), /Unsupported release target/);
  assert.doesNotThrow(() => validateComponentVersions(manifest, {
    tauriVersion: "0.2.0", cargoVersion: "0.2.0",
  }));
  assert.throws(() => validateComponentVersions(manifest, {
    tauriVersion: "0.1.0", cargoVersion: "0.2.0",
  }), /tauriVersion/);
});

test("production signing is required unless unsigned mode is explicit", () => {
  assert.throws(() => validateMacOSReleaseEnvironment({}), /APPLE_SIGNING_IDENTITY/);
  assert.doesNotThrow(() => validateMacOSReleaseEnvironment({}, { allowUnsigned: true }));
  const signed = {
    APPLE_SIGNING_IDENTITY: "Developer ID Application: Example",
    APPLE_ID: "release@example.test",
    APPLE_PASSWORD: "password",
    APPLE_TEAM_ID: "TEAM",
  };
  assert.throws(
    () => validateMacOSReleaseEnvironment(signed),
    /TAURI_SIGNING_PRIVATE_KEY.*TAURI_SIGNING_PRIVATE_KEY_PASSWORD/,
  );
  const signedUpdater = {
    ...signed,
    TAURI_SIGNING_PRIVATE_KEY: "updater private key",
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "updater key password",
  };
  assert.doesNotThrow(() => validateMacOSReleaseEnvironment(signedUpdater));
  assert.throws(
    () => validateMacOSReleaseEnvironment(signedUpdater, { allowUnsigned: true }),
    /--allow-unsigned cannot be used/,
  );
});

test("Tauri signing configuration follows the manifest", () => {
  const signed = JSON.parse(macosTauriSigningConfig(manifest, {
    APPLE_SIGNING_IDENTITY: "Developer ID Application: Example",
  }));
  assert.equal(signed.bundle.createUpdaterArtifacts, true);
  assert.deepEqual(signed.bundle.macOS, {
    signingIdentity: "Developer ID Application: Example",
    hardenedRuntime: true,
    entitlements: "entitlements.plist",
  });
  const unsigned = JSON.parse(macosTauriSigningConfig(manifest, {}, {
    allowUnsigned: true,
  }));
  assert.equal(unsigned.bundle.createUpdaterArtifacts, false);
  assert.deepEqual(
    macosTauriBuildEnvironment({ EXISTING: "yes" }, { allowUnsigned: true }),
    { EXISTING: "yes", CI: "true" },
  );
});

test("Tauri builds only the shipping desktop binary", () => {
  const args = tauriBuildArguments(manifest, manifest.targets[0], {}, {
    allowUnsigned: true,
  });
  assert.deepEqual(args.slice(-3), ["--", "--bin", "ticketry"]);
});

test("release Tauri builds compile chat unless TICKETRY_AGENT_CHAT=0", () => {
  const featuresFor = (environment) => {
    const args = tauriBuildArguments(manifest, manifest.targets[0], environment, { allowUnsigned: true });
    const features = args.indexOf("--features");
    return features === -1 ? undefined : args[features + 1];
  };
  assert.equal(featuresFor({}), "agent-chat");
  assert.equal(featuresFor({ TICKETRY_AGENT_CHAT: "1" }), "agent-chat");
  assert.equal(featuresFor({ TICKETRY_AGENT_CHAT: "0" }), undefined);
  assert.throws(() => featuresFor({ TICKETRY_AGENT_CHAT: "yes" }), /unset, 1 or 0/);
});

test("release arguments preserve validation and unsigned controls", () => {
  assert.deepEqual(parseArguments(["--target", "macos-aarch64", "--validate"]), {
    target: "macos-aarch64", validateOnly: true, allowUnsigned: false, allowDirty: false,
  });
  assert.equal(parseArguments(["--allow-unsigned"]).allowUnsigned, true);
  assert.throws(() => parseArguments(["--unknown"]), /Unknown release build option/);
});

test("dirty builds require unsigned local mode", () => {
  assert.equal(
    parseArguments(["--allow-unsigned", "--allow-dirty"]).allowDirty,
    true,
  );
  assert.throws(
    () => parseArguments(["--allow-dirty"]),
    /--allow-dirty requires --allow-unsigned/,
  );
});

test("repository release inputs validate without a packaged service", async () => {
  await assert.doesNotReject(validateReleaseInputs(manifest, studioRoot, {
    includeFrontendOutputs: false,
  }));
});

test("bundle discovery returns the manifest-declared updater artifacts", async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), "ticketry-bundles-"));
  const bundleRoot = path.join(
    root,
    "src-tauri",
    "target",
    manifest.targets[0].rust_target,
    "release",
    "bundle",
  );
  const app = path.join(bundleRoot, "macos", "Ticketry.app");
  const dmg = path.join(bundleRoot, "dmg", "Ticketry_0.2.0_aarch64.dmg");
  const updaterArchive = path.join(bundleRoot, "macos", "Ticketry.app.tar.gz");
  const updaterSignature = `${updaterArchive}.sig`;
  await Promise.all([
    mkdir(app, { recursive: true }),
    mkdir(path.dirname(dmg), { recursive: true }),
  ]);
  await Promise.all([
    writeFile(dmg, "dmg"),
    writeFile(updaterArchive, "updater archive"),
    writeFile(updaterSignature, "updater signature"),
  ]);
  try {
    assert.deepEqual(
      await bundleArtifacts(manifest, manifest.targets[0], { root }),
      { app, dmg, updaterArchive, updaterSignature },
    );
    await rm(updaterSignature);
    await assert.rejects(
      bundleArtifacts(manifest, manifest.targets[0], { root }),
      /exactly one \.app\.tar\.gz and its matching \.app\.tar\.gz\.sig/,
    );
    await writeFile(updaterSignature, "updater signature");
    const mismatchedManifest = structuredClone(manifest);
    mismatchedManifest.artifacts.tauri.bundle_formats = ["app", "dmg"];
    await assert.rejects(
      bundleArtifacts(mismatchedManifest, mismatchedManifest.targets[0], { root }),
      /do not match the release manifest/,
    );
    await rm(updaterArchive);
    await assert.rejects(
      bundleArtifacts(manifest, manifest.targets[0], { root }),
      /do not match the release manifest/,
    );
    await rm(updaterSignature);
    assert.deepEqual(
      await bundleArtifacts(manifest, manifest.targets[0], { root, allowUnsigned: true }),
      {
        app,
        dmg,
        updaterArchive: undefined,
        updaterSignature: undefined,
      },
    );
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("release inputs reject a Tauri updater endpoint that differs from the manifest feed", async () => {
  const mismatchedFeed = structuredClone(manifest);
  mismatchedFeed.release_policy.update.feed.repository = "ticketry-hq/ticketry-update-test-fixture";
  mismatchedFeed.release_policy.update.feed.latest_url =
    "https://github.com/ticketry-hq/ticketry-update-test-fixture/releases/latest/download/latest.json";

  await assert.rejects(
    validateReleaseInputs(mismatchedFeed, studioRoot, { includeFrontendOutputs: false }),
    {
      name: "Error",
      message: /plugins\.updater\.endpoints\[0\].*must match release_policy\.update\.feed\.latest_url/,
    },
  );
});

test("unsigned bundle verification checks only the app and hook binaries", async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), "ticketry-release-"));
  const app = path.join(root, "Ticketry.app");
  const executable = path.join(app, "Contents", "MacOS", "ticketry");
  const hook = path.join(app, "Contents", "MacOS", "ticketry-hook");
  const resources = path.join(app, "Contents", "Resources");
  await Promise.all([
    mkdir(path.dirname(executable), { recursive: true }),
    mkdir(path.join(resources, "terminfo", "78"), { recursive: true }),
    mkdir(path.join(resources, "ghostty", "shell-integration", "zsh"), { recursive: true }),
  ]);
  await Promise.all([
    writeFile(executable, ""),
    writeFile(hook, ""),
    // CODING-1486 — the shipping bundle carries the pinned libghostty runtime.
    writeFile(path.join(resources, "terminfo", "78", "xterm-ghostty"), ""),
    writeFile(
      path.join(resources, "ghostty", "shell-integration", "zsh", "ghostty-integration"),
      "",
    ),
  ]);
  const calls = [];
  try {
    await verifyMacOSBundle(manifest, manifest.targets[0], { app }, {
      allowUnsigned: true,
      capture: async (command, args, label) => {
        calls.push([command, ...args, label]);
        return "arm64";
      },
      execute: async (command, args, label) => calls.push([command, ...args, label]),
      log: () => {},
    });
  } finally {
    await rm(root, { recursive: true, force: true });
  }
  assert.equal(calls.filter(([command]) => command === "lipo").length, 2);
  assert.equal(calls.some(([command, ...args]) => command === hook
    && args[0] === "mcp" && args[1] === "--help"), true);
  assert.equal(calls.some((call) => call.join(" ").includes("sidecar")), false);
});

test("bundle verification rejects stale helpers", async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), "ticketry-release-stale-"));
  const app = path.join(root, "Ticketry.app");
  const resources = path.join(app, "Contents", "Resources");
  const executableDirectory = path.join(app, "Contents", "MacOS");
  await Promise.all([
    mkdir(executableDirectory, { recursive: true }),
    mkdir(path.join(resources, "terminfo", "78"), { recursive: true }),
    mkdir(path.join(resources, "ghostty", "shell-integration", "zsh"), { recursive: true }),
  ]);
  await Promise.all([
    writeFile(path.join(executableDirectory, "ticketry"), ""),
    writeFile(path.join(executableDirectory, "ticketry-hook"), ""),
    writeFile(path.join(executableDirectory, "verify_slice6_copy"), ""),
    writeFile(path.join(resources, "terminfo", "78", "xterm-ghostty"), ""),
    writeFile(path.join(resources, "ghostty", "shell-integration", "zsh", "ghostty-integration"), ""),
  ]);
  try {
    await assert.rejects(
      verifyMacOSBundle(manifest, manifest.targets[0], { app }),
      /unexpected helpers: verify_slice6_copy/,
    );
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("staging emits app, installer, and Rust runtime metadata", async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), "ticketry-stage-"));
  const app = path.join(root, "source", "Ticketry.app");
  const dmg = path.join(root, "source", "Ticketry_0.2.0_aarch64.dmg");
  const updaterArchive = path.join(root, "source", "Ticketry.app.tar.gz");
  const updaterSignature = `${updaterArchive}.sig`;
  await mkdir(app, { recursive: true });
  await writeFile(path.join(app, "marker"), "app");
  await writeFile(dmg, "dmg");
  await writeFile(updaterArchive, "updater archive");
  await writeFile(updaterSignature, "updater signature");
  try {
    const destination = await stageTarget(
      manifest,
      manifest.targets[0],
      { app, dmg, updaterArchive, updaterSignature },
      { root },
    );
    const metadata = JSON.parse(
      await readFile(path.join(destination, "release-metadata.json"), "utf8"),
    );
    assert.deepEqual(metadata.components, {
      app_version: "0.2.0",
      runtime_protocol: "1",
      database_schema: "forward-migrations-required",
    });
    assert.equal(metadata.signed, true);
    assert.equal(metadata.notarized, true);
    assert.equal(
      await readFile(path.join(destination, "Ticketry.app.tar.gz"), "utf8"),
      "updater archive",
    );
    assert.equal(
      await readFile(path.join(destination, "Ticketry.app.tar.gz.sig"), "utf8"),
      "updater signature",
    );
    const mismatchedSignature = path.join(root, "source", "Other.app.tar.gz.sig");
    await writeFile(mismatchedSignature, "other updater signature");
    await assert.rejects(
      stageTarget(
        manifest,
        manifest.targets[0],
        { app, dmg, updaterArchive, updaterSignature: mismatchedSignature },
        { root },
      ),
      /matching signature/,
    );
    await assert.rejects(
      stageTarget(manifest, manifest.targets[0], { app, dmg }, { root }),
      /updater archive and matching signature/,
    );
    const unsignedDestination = await stageTarget(
      manifest,
      manifest.targets[0],
      { app, dmg },
      { allowUnsigned: true, root },
    );
    const unsignedMetadata = JSON.parse(
      await readFile(path.join(unsignedDestination, "release-metadata.json"), "utf8"),
    );
    assert.equal(unsignedMetadata.signed, false);
    assert.equal(unsignedMetadata.notarized, false);
    await assert.rejects(
      readFile(path.join(unsignedDestination, "Ticketry.app.tar.gz")),
      /ENOENT/,
    );
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("release metadata contains no retired service component", () => {
  const metadata = releaseMetadata(manifest, manifest.targets[0]);
  assert.equal("sidecar_version" in metadata.components, false);
  assert.equal(metadata.release_version, "0.2.0");
});
