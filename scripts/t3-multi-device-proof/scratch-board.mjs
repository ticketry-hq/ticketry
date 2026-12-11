import { access, mkdir, realpath, stat, writeFile } from "node:fs/promises";
import { basename, isAbsolute, join } from "node:path";

const exactTest = "t3_transport::confirms_join_and_replicates_both_ways_over_t3_preview";

export async function checkBoard({ binary, root, source, destination, pairingCode, testPath, children }) {
  if (!isAbsolute(testPath)) throw new Error("Use an absolute compiled Board test executable path");
  const executable = await realpath(testPath);
  if (!/^board_sync_tracer-[a-f0-9]+$/.test(basename(executable)) || !(await stat(executable)).isFile()) {
    throw new Error("Expected the Cargo test executable board_sync_tracer-<hash>");
  }
  await access(executable, 1);

  const [sourceCode, destinationCode] = await Promise.all([
    pairingCode(binary, source.home),
    pairingCode(binary, destination.home),
  ]);
  const fixture = join(root, "board-fixture.json");
  const home = join(root, "board-test-home");
  await mkdir(home, { mode: 0o700 });
  await writeFile(fixture, JSON.stringify({
    source: { origin: source.origin, environmentId: source.id, pairingCode: sourceCode },
    destination: { origin: destination.origin, environmentId: destination.id, pairingCode: destinationCode },
  }), { mode: 0o600, flag: "wx" });

  const test = Bun.spawn([executable, exactTest, "--ignored", "--exact"], {
    cwd: home,
    env: {
      HOME: home, CFFIXED_USER_HOME: home, TMPDIR: home,
      PATH: "/usr/bin:/bin:/usr/sbin:/sbin", SHELL: "/usr/bin/true",
      TICKETRY_T3_BOARD_FIXTURE: fixture,
    },
    stdin: "ignore", stdout: "pipe", stderr: "pipe", timeout: 90000,
  });
  children.push(test);
  const [stdout, stderr, code] = await Promise.all([
    new Response(test.stdout).text(), new Response(test.stderr).text(), test.exited,
  ]);
  const redact = (value) => value.replaceAll(sourceCode, "[redacted]").replaceAll(destinationCode, "[redacted]");
  if (stdout) process.stdout.write(redact(stdout));
  if (stderr) process.stderr.write(redact(stderr));
  if (code !== 0 || !stdout.includes(`test ${exactTest} ... ok`)) {
    throw new Error("The exact Board transport test did not pass");
  }
}
