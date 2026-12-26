import assert from "node:assert/strict";
import { execFile, spawnSync } from "node:child_process";
import {
  appendFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync,
  symlinkSync, writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test, { after } from "node:test";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

// The script's PATH is the fakes below, these tools and `/bin`. It leaves out
// the rest of `/usr/bin`, so a check cannot fall back to the machine's own `nm`.
const SYSTEM_TOOLS = ["awk", "basename", "dirname", "grep", "sed", "shasum", "touch", "tr"];

// A fake library is a text file: `arch:`, `symbol:` and `unreadable` lines say
// what the fake `nm` and `lipo` report for it.
const GOOD_LIBRARY = "arch:arm64\nsymbol:_ghostty_app_new\nsymbol:_ghostty_init\n";

const FAKES = {
  uname: 'case "$1" in -s) echo Darwin;; -m) echo arm64;; esac',
  nm: `grep -q '^unreadable' "$1" && { echo "nm: $1: not an object file" >&2; exit 1; }
sed -n 's/^symbol:/0000000000000000 T /p' "$1"`,
  lipo: `sed -n 's/^arch://p' "$2"`,
  xcrun: `case "$1" in
  --find) echo "/fake/$2";;
  --show-sdk-path) echo "/fake/SDKs/MacOSX.sdk";;
  --show-sdk-version) echo "$FAKE_SDK_VERSION";;
  --show-sdk-build-version) echo "BUILD$FAKE_SDK_VERSION";;
esac`,
  xcodebuild: "echo 'Xcode 26.1.1'; echo 'Build version 17B100'",
  curl: `echo curl >> "$FAKE_LOG"
while [ "$1" != "-o" ]; do shift; done
echo archive > "$2"`,
  // Extracts a Zig that builds whatever library the test asked for.
  tar: `while [ "$1" != "-C" ]; do shift; done
mkdir "$2/zig-aarch64-macos-0.15.2"
cp "$FAKE_ZIG" "$2/zig-aarch64-macos-0.15.2/zig"`,
  git: `echo "git $*" >> "$FAKE_LOG"
if [ "$1" = clone ]; then
  while [ $# -gt 1 ]; do shift; done
  mkdir -p "$1/.git"
elif [ "$3" = apply ]; then
  cat "$4" >> "$2/applied-patches"
fi`,
};

const FAKE_ZIG = `#!/bin/sh
echo "zig $PWD" >> "$FAKE_LOG"
sleep "\${FAKE_BUILD_SECONDS:-0}"
mkdir -p zig-out/include zig-out/lib zig-out/share/ghostty/shell-integration/zsh zig-out/share/terminfo/78
echo header > zig-out/include/ghostty.h
cat "$FAKE_LIBRARY" > zig-out/lib/libghostty.a
sed 's/^/patch:/' applied-patches >> zig-out/lib/libghostty.a
echo integration > zig-out/share/ghostty/shell-integration/zsh/ghostty-integration
echo terminfo > zig-out/share/terminfo/78/xterm-ghostty
`;

// One set for the whole file: macOS inspects every new executable on first use.
const tools = mkdtempSync(path.join(tmpdir(), "ticketry-ghostty-tools-"));
after(() => rmSync(tools, { recursive: true, force: true }));
for (const tool of SYSTEM_TOOLS) symlinkSync(`/usr/bin/${tool}`, path.join(tools, tool));
for (const [name, body] of Object.entries(FAKES)) {
  writeFileSync(path.join(tools, name), `#!/bin/sh\n${body}\n`, { mode: 0o755 });
}
writeFileSync(path.join(tools, "fake-zig"), FAKE_ZIG, { mode: 0o755 });

function workspace(t) {
  const root = mkdtempSync(path.join(tmpdir(), "ticketry-ghostty-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const cache = path.join(root, "cache");
  const log = path.join(root, "calls.log");
  const library = path.join(root, "built-library");
  writeFileSync(library, GOOD_LIBRARY);
  writeFileSync(log, "");

  const environment = {
    HOME: root, PATH: `${tools}:/bin`, MUXED_LIBGHOSTTY_CACHE_DIR: cache,
    FAKE_LOG: log, FAKE_ZIG: path.join(tools, "fake-zig"), FAKE_LIBRARY: library, FAKE_SDK_VERSION: "26.1",
  };
  return {
    root, cache, library,
    /** Calls to the network and the compiler since the last time this was asked. */
    calls() {
      const calls = readFileSync(log, "utf8").split("\n").filter(Boolean);
      writeFileSync(log, "");
      return calls;
    },
    prebuilt() {
      const directory = path.join(cache, "prebuilt");
      return existsSync(directory)
        ? readdirSync(directory).sort().map((name) => path.join(directory, name))
        : [];
    },
    worktree(name) {
      const directory = path.join(root, name);
      const scripts = path.join(directory, "scripts");
      const vendor = path.join(directory, "src-tauri/vendor/libghostty");
      mkdirSync(scripts, { recursive: true });
      mkdirSync(vendor, { recursive: true });
      writeFileSync(path.join(vendor, "README.md"), "tracked");
      writeFileSync(path.join(vendor, ".gitignore"), "/*\n");
      for (const file of ["prepare-libghostty.sh", "libghostty-macos-static.patch"]) {
        cpSync(new URL(file, import.meta.url), path.join(scripts, file));
      }
      const script = path.join(scripts, "prepare-libghostty.sh");
      return {
        vendor,
        library: path.join(vendor, "lib/libghostty.a"),
        patch: path.join(scripts, "libghostty-macos-static.patch"),
        run: (extra = {}) => spawnSync("/bin/sh", [script], {
          env: { ...environment, ...extra }, encoding: "utf8",
        }),
        start: (extra = {}) => execFileAsync("/bin/sh", [script], { env: { ...environment, ...extra } }),
      };
    },
  };
}

function assertPrepared(result, pattern) {
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, pattern);
}

const zigRuns = (calls) => calls.filter((call) => call.startsWith("zig "));

test("a fresh worktree restores the prebuilt library without the network or a compiler", (t) => {
  const space = workspace(t);
  const first = space.worktree("first");
  assertPrepared(first.run(), /Prepared libghostty v1\.3\.1/);
  assert.equal(zigRuns(space.calls()).length, 1);
  assert.equal(space.prebuilt().length, 1);

  const second = space.worktree("second");
  assertPrepared(second.run(), /from prebuilt cache/);
  assert.deepEqual(space.calls(), []);
  assert.deepEqual(readFileSync(second.library), readFileSync(first.library));
  for (const [file, content] of [
    ["ARCH", "arm64\n"],
    ["SDK", "MacOSX-26.1-BUILD26.1-xcode-26.1.1-17B100\n"],
    ["resources/terminfo/78/xterm-ghostty", "terminfo\n"],
    // Git tracks these beside the generated files.
    ["README.md", "tracked"],
    [".gitignore", "/*\n"],
  ]) {
    assert.equal(readFileSync(path.join(second.vendor, file), "utf8"), content, file);
  }
  // No staging directory is left beside the library, where Git would see it.
  assert.deepEqual(readdirSync(path.dirname(second.vendor)), ["libghostty"]);

  assertPrepared(second.run(), /is current/);
  assert.deepEqual(space.calls(), []);
});

test("a library is refused when nm is missing", (t) => {
  const space = workspace(t);
  const tree = space.worktree("tree");
  assertPrepared(tree.run(), /Prepared/);
  space.calls();
  const withoutNm = path.join(space.root, "tools-without-nm");
  mkdirSync(withoutNm);
  for (const tool of readdirSync(tools).filter((name) => name !== "nm")) {
    symlinkSync(path.join(tools, tool), path.join(withoutNm, tool));
  }
  const PATH = `${withoutNm}:/bin`;

  const staged = tree.run({ PATH });
  assert.notEqual(staged.status, 0);
  assert.match(staged.stderr, /nm is not available/);

  const fresh = space.worktree("fresh");
  assert.notEqual(fresh.run({ PATH }).status, 0);
  assert.ok(!existsSync(fresh.library));
  // The cached library may be fine, so a missing tool does not discard it.
  assert.equal(space.prebuilt().length, 1);
  assert.deepEqual(space.calls(), []);
});

for (const [label, content, reason] of [
  ["nm cannot read", "unreadable\narch:arm64\n", /nm could not read/],
  ["has no symbols", "arch:arm64\n", /does not define the libghostty API/],
  ["contains Sentry", `${GOOD_LIBRARY}symbol:_sentry_init\n`, /embedded crash handler/],
  ["contains Breakpad", `${GOOD_LIBRARY}symbol:_google_breakpad_handler\n`, /embedded crash handler/],
  ["is built for another architecture", GOOD_LIBRARY.replace("arm64", "x86_64"), /not arm64/],
]) {
  test(`a library that ${label} is refused when staged, cached or freshly built`, (t) => {
    const space = workspace(t);
    const tree = space.worktree("tree");
    assertPrepared(tree.run(), /Prepared/);
    const good = readFileSync(tree.library, "utf8");
    space.calls();

    writeFileSync(tree.library, content);
    const restaged = tree.run();
    assertPrepared(restaged, /from prebuilt cache/);
    assert.match(restaged.stderr, reason);
    assert.equal(readFileSync(tree.library, "utf8"), good);
    assert.deepEqual(space.calls(), []);

    writeFileSync(path.join(space.prebuilt()[0], "lib/libghostty.a"), content);
    const fresh = space.worktree("fresh");
    const rebuilt = fresh.run();
    assertPrepared(rebuilt, /Prepared/);
    assert.match(rebuilt.stderr, /Discarding damaged prebuilt libghostty/);
    assert.equal(zigRuns(space.calls()).length, 1);
    assert.equal(readFileSync(fresh.library, "utf8"), good);
    assert.equal(readFileSync(path.join(space.prebuilt()[0], "lib/libghostty.a"), "utf8"), good);

    rmSync(space.cache, { recursive: true });
    writeFileSync(space.library, content);
    const unbuilt = space.worktree("unbuilt");
    const refused = unbuilt.run();
    assert.notEqual(refused.status, 0);
    assert.match(refused.stderr, /refusing to stage it/);
    assert.ok(!existsSync(unbuilt.library));
    assert.deepEqual(space.prebuilt(), []);
  });
}

test("an incomplete prebuilt library is rebuilt and replaced", (t) => {
  const space = workspace(t);
  assertPrepared(space.worktree("first").run(), /Prepared/);
  space.calls();
  const entry = path.join(space.prebuilt()[0], "resources/terminfo/78/xterm-ghostty");
  rmSync(entry);

  assertPrepared(space.worktree("second").run(), /Prepared/);
  assert.equal(zigRuns(space.calls()).length, 1);
  assert.ok(existsSync(entry));
  assertPrepared(space.worktree("third").run(), /from prebuilt cache/);
});

test("a changed patch or SDK builds a separate library", (t) => {
  const space = workspace(t);
  const tree = space.worktree("tree");
  assertPrepared(tree.run(), /Prepared/);
  space.calls();

  assertPrepared(tree.run({ FAKE_SDK_VERSION: "26.2" }), /Prepared/);
  assert.equal(zigRuns(space.calls()).length, 1);
  assert.equal(space.prebuilt().length, 2);

  appendFileSync(tree.patch, "changed-patch\n");
  assertPrepared(tree.run(), /Prepared/);
  assert.equal(zigRuns(space.calls()).length, 1);
  assert.equal(space.prebuilt().length, 3);
  assert.match(readFileSync(tree.library, "utf8"), /patch:changed-patch/);

  // The first library is still cached for branches that did not change.
  assertPrepared(space.worktree("unchanged").run(), /from prebuilt cache/);
  assert.deepEqual(space.calls(), []);
});

test("worktrees preparing one recipe at once build it once", async (t) => {
  const space = workspace(t);
  const trees = ["first", "second", "third"].map((name) => space.worktree(name));
  await Promise.all(trees.map((tree) => tree.start({ FAKE_BUILD_SECONDS: "1" })));
  const calls = space.calls();
  assert.equal(calls.filter((call) => call === "curl").length, 1);
  assert.equal(zigRuns(calls).length, 1);
  for (const tree of trees) assertPrepared(tree.run(), /is current/);
});

test("worktrees with different patches build at once in separate checkouts", async (t) => {
  const space = workspace(t);
  const trees = ["first", "second"].map((name) => space.worktree(name));
  for (const [index, tree] of trees.entries()) appendFileSync(tree.patch, `branch-${index}\n`);
  await Promise.all(trees.map((tree) => tree.start({ FAKE_BUILD_SECONDS: "1" })));
  const builds = zigRuns(space.calls());
  assert.equal(builds.length, 2);
  assert.notEqual(builds[0], builds[1]);
  for (const [index, tree] of trees.entries()) {
    const branches = readFileSync(tree.library, "utf8").match(/patch:branch-\d/g);
    assert.deepEqual(branches, [`patch:branch-${index}`]);
  }
});

test("a lock left by a dead process does not block preparation", (t) => {
  const space = workspace(t);
  const lock = path.join(space.cache, ".lock");
  const dead = spawnSync("/bin/sh", ["-c", "echo $$"], { encoding: "utf8" }).stdout;
  mkdirSync(lock, { recursive: true });
  writeFileSync(path.join(lock, "pid"), dead);
  assertPrepared(space.worktree("tree").run(), /Prepared/);
  assert.ok(!existsSync(lock));
});
