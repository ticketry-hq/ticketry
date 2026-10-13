import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

/**
 * Runtime feature flags, Installation feature flags, profiles, and
 * recent-project lists stay retired from live code.
 *
 * A Module's folder is its own typed ModuleLink row, and this version ships one
 * installation project with no runtime gates over it. This test fails when any
 * of those retired concepts reappears in a shipping source file, which is the
 * cheapest way to keep the removal from being undone one convenient import at a
 * time.
 *
 * A Build edition is allowed because it is not a flag: it is a compile-time
 * constant chosen by `TICKETRY_EDITION` when the app is built, read through one
 * frontend module, and changed only by rebuilding. The edition guards below
 * keep it from drifting into a runtime toggle — no reads from the environment
 * at runtime, URL parameters, browser storage or settings, no edition concept
 * in the published contract, and no second availability switch beside it.
 *
 * Historical migration remains legal: the Rust host still reads a legacy
 * `profiles.json` so a previous install's links can be imported once. Nothing
 * in the frontend does.
 */

// Vitest runs from the Studio workspace root.
const STUDIO_ROOT = process.cwd();
const REPOSITORY_ROOT = join(STUDIO_ROOT, "..");
const SOURCE_ROOT = join(STUDIO_ROOT, "src");
const THIS_GUARD = join(SOURCE_ROOT, "test/profileAndFeatureRemoval.test.ts");

/** Directories that are not shipping frontend code. */
const SKIPPED_DIRECTORIES = new Set(["generated", "node_modules", "test"]);

/** The generated contract is regenerated, never hand-edited, so it is checked
 * separately and by name rather than by pattern. */
const GENERATED_SDL = join(
  STUDIO_ROOT,
  "src/graphql-foundation/generated/schema.graphql",
);

/** The one frontend module allowed to read the compiled edition define. */
const EDITION_MODULE = "src/shared/config/edition.ts";

type NamedPattern = { name: string; pattern: RegExp };

const RETIRED_PATTERNS: NamedPattern[] = [
  { name: "profile transport", pattern: /profileTransport/ },
  { name: "local settings profile graph", pattern: /local_settings|LocalProfile/ },
  { name: "profile selection", pattern: /recent_profile_index|recentProfileIndex/ },
  { name: "per-project recent module map", pattern: /recent_module_ids/ },
  { name: "recent-project list", pattern: /recentProjects|recent_project_id/ },
  { name: "feature flags", pattern: /replace_feature_flags|LocalFeatureFlags/ },
  { name: "feature gate reads", pattern: /features\.(sidebar|projects)\b/ },
  { name: "sidebar feature gate", pattern: /isSidebarEnabled/ },
  { name: "config store", pattern: /studio\/stores\/configStore/ },
];

/** The Roadmap availability switch that editions replaced. */
const RETIRED_ROADMAP_PATTERNS: NamedPattern[] = [
  { name: "TICKETRY_ROADMAP_ENABLED", pattern: /TICKETRY_ROADMAP_ENABLED/ },
  { name: "__TICKETRY_ROADMAP_ENABLED__", pattern: /__TICKETRY_ROADMAP_ENABLED__/ },
  { name: "ROADMAP_ENABLED", pattern: /ROADMAP_ENABLED/ },
  {
    name: "Roadmap availability policy",
    pattern: /roadmapAvailability|resolveRoadmapAvailability|roadmap-build-policy|roadmap-off/,
  },
];

/** Ways a build edition could be read at runtime instead of compiled in. */
const RUNTIME_EDITION_SOURCES: NamedPattern[] = [
  {
    name: "environment",
    pattern: /import\.meta\.env\b[^;\n]*edition|edition[^;\n]*=\s*import\.meta\.env\b/i,
  },
  {
    name: "URL parameter",
    pattern: /(URLSearchParams|searchParams|useSearchParams|location\.(search|hash))[^;\n]*edition|[?&#]edition=/i,
  },
  {
    name: "browser storage",
    pattern: /(localStorage|sessionStorage|indexedDB)[^;\n]*edition/i,
  },
  {
    name: "settings",
    pattern: /setting\w*[^;\n]*(\.edition\b|["'`][\w.-]*edition[\w.-]*["'`])/i,
  },
];

function sourceFiles(directory: string, extensions: RegExp, skipped = SKIPPED_DIRECTORIES): string[] {
  return readdirSync(directory).flatMap((entry) => {
    const path = join(directory, entry);
    if (statSync(path).isDirectory()) {
      return skipped.has(entry) ? [] : sourceFiles(path, extensions, skipped);
    }
    return extensions.test(entry) ? [path] : [];
  });
}

const isTestFile = (path: string) => /[.-]test\.[cm]?[jt]sx?$|\/tests?\/|_tests?\.rs$/.test(path);

function matchingNames(patterns: NamedPattern[], text: string): string[] {
  return patterns.filter(({ pattern }) => pattern.test(text)).map(({ name }) => name);
}

/** Every file whose text matches any pattern, keyed by its repository path. */
function offenders(paths: string[], patterns: NamedPattern[], root = STUDIO_ROOT): Record<string, string[]> {
  return Object.fromEntries(
    paths
      .map((path) => [relative(root, path), matchingNames(patterns, readFileSync(path, "utf8"))] as const)
      .filter(([, names]) => names.length > 0),
  );
}

/** Frontend source plus the Vite and Vitest configuration that builds it. */
function frontendBuildSources(): string[] {
  const configs = readdirSync(STUDIO_ROOT)
    .filter((name) => /^vite(st)?(\..+)?\.config\.ts$/.test(name))
    .map((name) => join(STUDIO_ROOT, name));
  const sources = sourceFiles(SOURCE_ROOT, /\.(ts|tsx|mts|mjs|js)$/, new Set(["node_modules"]));
  return [...sources, ...configs].filter((path) => path !== THIS_GUARD);
}

/** Shipping code, scripts and configuration across the repository. */
function shippingCodeScriptsAndConfigs(): string[] {
  const skipped = new Set(["generated", "node_modules", "target", "dist", "test", "tests"]);
  const code = /\.(ts|tsx|mts|mjs|cjs|js|sh|rs|toml|json|graphql)$/;
  const roots = [
    SOURCE_ROOT,
    join(STUDIO_ROOT, "scripts"),
    join(STUDIO_ROOT, "src-tauri/src"),
    join(STUDIO_ROOT, "src-tauri/crates"),
    join(REPOSITORY_ROOT, "scripts"),
    join(REPOSITORY_ROOT, "config"),
  ];
  const topLevelConfigs = [
    ...readdirSync(STUDIO_ROOT).filter((name) => /\.(json|ts)$/.test(name)).map((name) => join(STUDIO_ROOT, name)),
    ...readdirSync(REPOSITORY_ROOT).filter((name) => /\.json$/.test(name)).map((name) => join(REPOSITORY_ROOT, name)),
    join(STUDIO_ROOT, "src-tauri/Cargo.toml"),
    join(STUDIO_ROOT, "src-tauri/tauri.conf.json"),
  ];
  return [...roots.flatMap((root) => sourceFiles(root, code, skipped)), ...topLevelConfigs]
    .filter((path) => !isTestFile(path));
}

describe("profile and feature removal", () => {
  const files = sourceFiles(SOURCE_ROOT, /\.(ts|tsx|graphql)$/);

  it("finds shipping frontend sources to search", () => {
    expect(files.length).toBeGreaterThan(100);
  });

  it.each(RETIRED_PATTERNS)(
    "carries no $name in live frontend code",
    ({ pattern }) => {
      const offenders = files.filter((path) =>
        pattern.test(readFileSync(path, "utf8")),
      );

      expect(offenders.map((path) => relative(STUDIO_ROOT, path))).toEqual([]);
    },
  );

  it("publishes no profile or feature-flag operations in the generated contract", () => {
    const sdl = readFileSync(GENERATED_SDL, "utf8");

    expect(sdl).not.toMatch(/LocalSettings|LocalProfile|LocalFeatureFlags/);
    expect(sdl).not.toMatch(/local_settings|_local_profile|replace_feature_flags/);
    // The typed link that replaced them is the published contract.
    expect(sdl).toMatch(/ModuleLink/);
  });
});

describe("build edition stays a compile-time constant", () => {
  it.each([
    ["environment", "const edition = import.meta.env.VITE_TICKETRY_EDITION;"],
    ["environment", "const { TICKETRY_EDITION } = import.meta.env;"],
    ["URL parameter", 'const edition = new URLSearchParams(location.search).get("edition");'],
    ["URL parameter", 'window.location.assign("/?edition=core");'],
    ["browser storage", 'const edition = localStorage.getItem("ticketry.edition");'],
    ["browser storage", 'sessionStorage.setItem("edition", "core");'],
    ["settings", "const edition = appSettings.edition;"],
    ["settings", 'const edition = readSetting("studio.edition");'],
  ])("catches a planted %s read: %s", (source, planted) => {
    expect(matchingNames(RUNTIME_EDITION_SOURCES, planted)).toEqual([source]);
  });

  it.each([
    "export const EDITION: Edition = __TICKETRY_EDITION__;",
    "const edition = configuration.edition;",
    "document.documentElement.dataset.ticketryEdition = EDITION;",
    'if (editionHas("sprintPlanning")) return null;',
  ])("leaves a compile-time edition use alone: %s", (allowed) => {
    expect(matchingNames(RUNTIME_EDITION_SOURCES, allowed)).toEqual([]);
  });

  it("no shipping frontend code reads an edition from the environment, URL, storage or settings", () => {
    const shipping = frontendBuildSources().filter((path) => !isTestFile(path));
    expect(offenders(shipping, RUNTIME_EDITION_SOURCES)).toEqual({});
  });

  it("only the frontend edition module reads the compiled edition define", () => {
    const define: NamedPattern[] = [{ name: "define", pattern: /__TICKETRY_EDITION__/ }];
    expect(matchingNames(define, "const edition = __TICKETRY_EDITION__;")).toEqual(["define"]);

    expect(Object.keys(offenders(frontendBuildSources(), define))).toEqual([EDITION_MODULE]);
  });

  it.each([
    ["TICKETRY_ROADMAP_ENABLED", 'if (process.env.TICKETRY_ROADMAP_ENABLED === "1") build();'],
    ["__TICKETRY_ROADMAP_ENABLED__", "declare const __TICKETRY_ROADMAP_ENABLED__: boolean;"],
    ["ROADMAP_ENABLED", "export const ROADMAP_ENABLED = true;"],
    ["Roadmap availability policy", 'import { roadmapAvailability } from "./roadmap-build-policy.mjs";'],
  ])("catches a planted Roadmap availability name: %s", (name, planted) => {
    expect(matchingNames(RETIRED_ROADMAP_PATTERNS, planted)).toContain(name);
  });

  it("no Roadmap availability name remains in shipping code, scripts or configs", () => {
    const shipping = shippingCodeScriptsAndConfigs();
    expect(shipping.length).toBeGreaterThan(100);
    expect(offenders(shipping, RETIRED_ROADMAP_PATTERNS, REPOSITORY_ROOT)).toEqual({});
  });

  it("publishes no edition concept in the generated contract", () => {
    const editionConcept = /edition/i;
    expect("type AppSetting { edition: String }").toMatch(editionConcept);

    expect(readFileSync(GENERATED_SDL, "utf8")).not.toMatch(editionConcept);
  });
});
