// Keep native packaging and local tooling independent of Cloud result files.
import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";

const jobs = {
  "test:e2e:overhaul": "overhaul-e2e", "graphql:drift": "graphql",
  build: "web", typecheck: "typecheck", test: "test", "test:pocock": "pocock-test",
  "test:overhaul": "acceptance", "test:e2e": "e2e", "test:e2e:features": "features",
};

export function route(script, args, { platform, enrolled, env, launcher }) {
  if (!Object.hasOwn(jobs, script)) throw new Error("Unknown Ticketry script");
  const focused = ["test", "test:pocock"].includes(script)
    && args.some(arg => !arg.startsWith("-") && /\.test\.[jt]sx?$/.test(arg));
  const inspection = script === "test:e2e:features" && args.some(a => ["--check", "--list"].includes(a));
  const help = args.length === 1 && args[0] === "--help"
    && ["test", "test:pocock", "test:e2e", "typecheck"].includes(script);
  if (platform !== "darwin" || !enrolled || env.GITHUB_ACTIONS === "true" || env.CI === "true" ||
      env.TICKETRY_LOCAL === "1" || focused || inspection || help) {
    return ["bun", "run", "local:" + script, ...args];
  }
  const selection = script === "test:e2e:features" && args[0] === "--feature" ? args.slice(1) : args;
  const selector = selection.length === 1 && ["features", "e2e"].includes(jobs[script])
    && !selection[0].startsWith("-") ? ["--selector", selection[0]] : [];
  if (args.length && !selector.length) {
    throw new Error("Cloud suites cannot drop extra arguments. Use a focused unit test, or TICKETRY_LOCAL=1 for an explicit local run.");
  }
  const edition = script === "test:pocock" ? "pocock" : script === "test" ? "core" : (env.TICKETRY_EDITION ?? "pocock");
  if (!["core", "pocock"].includes(edition)) throw new Error("Choose core or pocock for TICKETRY_EDITION.");
  return [launcher, jobs[script], ".", edition, ...selector];
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const [command, ...args] = route(process.argv[2], process.argv.slice(3), {
      platform: process.platform, env: process.env,
      enrolled: existsSync(join(homedir(), ".config/ticketry-cloud/config.json")),
      launcher: join(homedir(), ".local/bin/ticketry-cloud"),
    });
    const result = spawnSync(command, args, { stdio: "inherit" });
    if (result.error) throw result.error;
    process.exitCode = result.status ?? 1;
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
