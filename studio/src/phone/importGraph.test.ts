import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { expect, it } from "vitest";

const studio = path.resolve(__dirname, "../..");

interface Graph {
  /** What loads before the first screen. */
  readonly first: string[];
  /** What only a later `import()` brings. */
  readonly later: string[];
}

/** Every Ticketry source file one entry pulls in, as the bundler sees it. */
function sourceFiles(entry: string): Graph {
  // Vite's own esbuild, as its command: its library does not load in jsdom.
  const vite = createRequire(path.join(studio, "package.json")).resolve("vite");
  const esbuild = path.join(path.dirname(createRequire(vite).resolve("esbuild")), "../bin/esbuild");
  const folder = mkdtempSync(path.join(tmpdir(), "phone-import-graph-"));
  try {
    const metafile = path.join(folder, "graph.json");
    execFileSync(esbuild, [
      entry, "--bundle", "--packages=external", "--format=esm", "--jsx=automatic", "--log-level=error",
      "--loader:.css=empty", "--external:*?url",
      `--metafile=${metafile}`, `--outfile=${path.join(folder, "page.js")}`,
    ], { cwd: studio });
    const { inputs } = JSON.parse(readFileSync(metafile, "utf8")) as {
      inputs: Record<string, { imports: { path: string; kind: string; external?: boolean }[] }>;
    };
    const reached = new Set([entry]);
    for (const file of reached) {
      for (const one of inputs[file]?.imports ?? []) {
        if (!one.external && one.kind !== "dynamic-import") reached.add(one.path);
      }
    }
    const own = Object.keys(inputs).filter((file) => file.startsWith("src/"));
    return { first: own.filter((file) => reached.has(file)), later: own.filter((file) => !reached.has(file)) };
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

// One import of a feature's index brings the desktop's 600 modules along, and
// a phone then loads all of them before its first screen.
it("keeps the desktop's screens out of the phone page", () => {
  const { first: files, later } = sourceFiles("src/phone/main.tsx");
  expect(files).toContain("src/phone/data/LivePhoneData.tsx");
  expect(files).toContain("src/shared/apollo/client.ts");
  // The stylesheet is the one thing the two pages share from there.
  expect(files.filter((file) => file.startsWith("src/app/"))).toEqual(["src/app/styles/tailwind.css"]);
  expect(files.length).toBeLessThan(220);

  // An iPhone never loads the iPad's layouts, and they bring no desktop screens either.
  expect(later).toContain("src/phone/pad/shell/PadLayout.tsx");
  expect(files.filter((file) => file.startsWith("src/phone/pad/"))).toEqual([]);
  expect(later.filter((file) => file.startsWith("src/app/"))).toEqual([]);
  expect(later.length).toBeLessThan(260);
});
