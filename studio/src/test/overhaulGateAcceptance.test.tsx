import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

function sourceFiles(directory: string, pattern: RegExp): string[] {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) {
      return entry.name === "target" ? [] : sourceFiles(path, pattern);
    }
    return pattern.test(entry.name) ? [path] : [];
  });
}

// A few cases are behaviors of the Rust crates rather than the Studio UI, so
// their marker lives with the Rust test that exercises them. The gate counts
// both places, which is what keeps one marker per case honest.
function markedFiles(): string[] {
  return [
    ...sourceFiles(join(process.cwd(), "src", "test"), /\.test\.tsx?$/),
    ...sourceFiles(join(process.cwd(), "src-tauri", "crates"), /\.rs$/),
  ];
}

// Keep the integrated allocation contiguous: missing or unexpected cases fail.
// Chat ticket runs (Phase 3) hold 926 to 930, the chat host install (Phase 5)
// 931 to 935, phone pairing (Phase 4) 936 to 938 and the attached T3
// server (Phase 6) 939 to 946, each added as its slice lands. Multi-device
// (CDN-3623) holds 947 onward; 985 is the attachment
// sync case already cited by the board-sharing feature map. The Ticketry phone
// app (CDN-3980) holds 1002 and 1003. iPad merge recovery (CDN-4101) holds 1004.
const acceptanceIds = [
  ...Array.from({ length: 930 }, (_, index) =>


    String(index + 1).padStart(2, "0")),
  "931",
  "932",
  "933",
  "934",
  "935",
  "936",
  "937",
  "938",
  "939",
  "940",
  "941",
  "942",
  "943",
  "944",
  "945",
  "946",
  "947",
  "948",
  "949",
  "950",
  "951",
  "952",
  "953",
  "954",
  "955",
  "956",
  "957",
  "958",
  "959",
  "960",
  "961",
  "962",
  "963",
  "964",
  "965",
  "966",
  "967",
  "968",
  "969",
  "970",
  "971",
  "972",
  "985",
  "990",
  "991",
  "992",
  "993",
  "994",
  "995",
  "996",
  "997",
  "998",
  "999",
  "1000",
  "1001",
  "1002",
  "1003",
  "1004",
];

describe("overhaul acceptance gate", () => {
  it("keeps one executable acceptance case for each formerly manual behavior", () => {
    const counts = new Map<string, number>();
    for (const file of markedFiles()) {
      const source = readFileSync(file, "utf8");
      // Two digits or more: the matrix passed one hundred cases, and a
      // two-digit-only pattern would silently fold `overhaul-100` into `10`.
      for (const match of source.matchAll(/\[overhaul-(\d{2,})\]/g)) {
        counts.set(match[1], (counts.get(match[1]) ?? 0) + 1);
      }
    }

    expect(Object.fromEntries(counts)).toEqual(
      Object.fromEntries(
        acceptanceIds.map((id) => [id, 1]),
      ),
    );
  });

  it("documents each allocated executable case once in the acceptance matrix", () => {
    const matrix = readFileSync(join(process.cwd(), "docs", "overhaul-acceptance.md"), "utf8");
    const ids = [...matrix.matchAll(/^\| (\d{2,}) \|/gm)].map((match) => match[1]);
    expect(ids).toEqual(acceptanceIds);
  });
});
