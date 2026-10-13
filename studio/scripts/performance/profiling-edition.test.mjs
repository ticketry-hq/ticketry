import assert from "node:assert/strict";
import test from "node:test";

import {
  assessDesktopBuild,
  measuredEdition,
  planAdapterBuild,
  planDesktopArtifactBuild,
  planFrontendBuild,
  resolveProfilingEdition,
} from "./profiling-edition.mjs";
import {
  assessPreparation,
  PREPARATION_SCHEMA_VERSION,
  preparedAdapterReasons,
} from "./provenance.mjs";

const featuresOf = (args) => {
  const index = args.indexOf("--features");
  return index === -1 ? [] : args[index + 1].split(",");
};

test("an invalid edition is refused before any profiling build is planned", () => {
  assert.throws(
    () => resolveProfilingEdition({ TICKETRY_EDITION: "pro" }),
    /TICKETRY_EDITION must be exactly/,
  );
});

test("the default edition builds the Pocock adapter without edition features", () => {
  const plan = planAdapterBuild(resolveProfilingEdition({}), "debug");
  assert.equal(plan.command, "cargo");
  assert.deepEqual(featuresOf(plan.args), []);
  assert.ok(!plan.args.includes("--release"));
  assert.equal(plan.environment.TICKETRY_EDITION, "pocock");
});

test("a core preparation builds the release adapter with edition-core", () => {
  const plan = planAdapterBuild(resolveProfilingEdition({ TICKETRY_EDITION: "core" }), "release");
  assert.deepEqual(featuresOf(plan.args), ["edition-core"]);
  assert.ok(plan.args.includes("--release"));
  assert.ok(plan.args.includes("ticketry_graphql_adapter"));
});

test("the profiling frontend compiles the same edition as the adapter", () => {
  const plan = planFrontendBuild(resolveProfilingEdition({ TICKETRY_EDITION: "core" }));
  assert.equal(plan.environment.TICKETRY_EDITION, "core");
  assert.ok(plan.args.includes("vite.performance.config.ts"));
});

test("a core desktop profiling host keeps desktop-acceptance and adds edition-core", () => {
  const editionBuild = resolveProfilingEdition({ TICKETRY_EDITION: "core" });
  const plan = planDesktopArtifactBuild(editionBuild, { edition: { edition: "core" } });
  assert.deepEqual(featuresOf(plan.args), ["desktop-acceptance", "edition-core"]);
  assert.equal(plan.environment.TICKETRY_EDITION, "core");
});

test("a desktop host is never built over a frontend prepared for the other edition", () => {
  const editionBuild = resolveProfilingEdition({});
  assert.throws(
    () => planDesktopArtifactBuild(editionBuild, { edition: { edition: "core" } }),
    /prepared for the core edition, not pocock/,
  );
  assert.throws(
    () => planDesktopArtifactBuild(editionBuild, null),
    /perf:prepare/,
  );
});

const preparedAt = "2026-10-12T00:00:00.000Z";

test("reusing a desktop host built for the other edition is refused", () => {
  const assessment = assessDesktopBuild(
    { edition: "core", builtAtMs: 1_000, preparedAt },
    { edition: "pocock", preparedAt, binary: "/ticketry", exists: () => true, stat: () => ({ mtimeMs: 1_000 }) },
  );
  assert.equal(assessment.current, false);
  assert.ok(assessment.reasons.some((reason) => reason.includes("core edition, not pocock")));
});

test("a desktop host rebuilt outside profiling is not reused", () => {
  const assessment = assessDesktopBuild(
    { edition: "pocock", builtAtMs: 1_000, preparedAt },
    { edition: "pocock", preparedAt, binary: "/ticketry", exists: () => true, stat: () => ({ mtimeMs: 9_000 }) },
  );
  assert.equal(assessment.current, false);
  assert.ok(assessment.reasons.some((reason) => reason.includes("rebuilt after")));
});

test("an unrecorded desktop host is not reused", () => {
  const assessment = assessDesktopBuild(null, {
    edition: "pocock",
    preparedAt,
    binary: "/ticketry",
    exists: () => true,
    stat: () => ({ mtimeMs: 1_000 }),
  });
  assert.equal(assessment.current, false);
});

test("a preparation recorded for the other edition is stale", () => {
  const assessment = assessPreparation({
    schemaVersion: PREPARATION_SCHEMA_VERSION,
    edition: { edition: "core", source: "explicit" },
    source: { sourceFingerprint: "aaa" },
    adapter: { profile: "debug", builtAtMs: 1_000 },
  }, {
    fingerprint: { sourceFingerprint: "aaa" },
    edition: "pocock",
    adapterProfile: "debug",
    adapterBinary: "/adapter",
    buildDirectory: "/bundle",
    exists: () => true,
    stat: () => ({ mtimeMs: 1_000 }),
  });
  assert.equal(assessment.current, false);
  assert.ok(assessment.reasons.some((reason) => reason.includes("core edition, not pocock")));
});

test("a preparation matching the current edition is current", () => {
  const assessment = assessPreparation({
    schemaVersion: PREPARATION_SCHEMA_VERSION,
    edition: { edition: "core", source: "explicit" },
    source: { sourceFingerprint: "aaa" },
    adapter: { profile: "debug", builtAtMs: 1_000 },
  }, {
    fingerprint: { sourceFingerprint: "aaa" },
    edition: "core",
    adapterProfile: "debug",
    adapterBinary: "/adapter",
    buildDirectory: "/bundle",
    exists: () => true,
    stat: () => ({ mtimeMs: 1_000 }),
  });
  assert.deepEqual(assessment.reasons, []);
});

test("a desktop host embedding an earlier preparation is not reused", () => {
  const assessment = assessDesktopBuild(
    { edition: "pocock", builtAtMs: 1_000, preparedAt },
    {
      edition: "pocock",
      preparedAt: "2026-10-12T01:00:00.000Z",
      binary: "/ticketry",
      exists: () => true,
      stat: () => ({ mtimeMs: 1_000 }),
    },
  );
  assert.equal(assessment.current, false);
  assert.ok(assessment.reasons.some((reason) => reason.includes("earlier perf:prepare")));
});

test("a stale run is labeled with the edition it measured, not the requested one", () => {
  assert.equal(measuredEdition({ edition: { edition: "core" } }, "pocock"), "core");
  assert.equal(measuredEdition(null, "pocock"), null);
});

test("an adapter rebuilt in place after preparation is not used to seed", () => {
  const reasons = preparedAdapterReasons(
    { adapter: { profile: "debug", builtAtMs: 1_000 } },
    { adapterBinary: "/adapter", exists: () => true, stat: () => ({ mtimeMs: 9_000 }) },
  );
  assert.ok(reasons.some((reason) => reason.includes("rebuilt after preparation")));
  assert.deepEqual(preparedAdapterReasons(
    { adapter: { profile: "debug", builtAtMs: 1_000 } },
    { adapterBinary: "/adapter", exists: () => true, stat: () => ({ mtimeMs: 1_000 }) },
  ), []);
});
