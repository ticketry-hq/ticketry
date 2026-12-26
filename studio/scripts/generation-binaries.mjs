import { runCommand } from "./bounded-command.mjs";

/** The only `ticketry-dev-tools` binaries that generation runs. */
export const GENERATION_BINARIES = [
  "prepare_foundation_generation_db",
  "prepare_terminal_generation_db",
  "prepare_execution_generation_db",
  "prepare_sprint_generation_db",
  "export_foundation_schema",
  "export_foundation_bindings",
];

function messages(stdout) {
  return stdout.split("\n").filter((line) => line.startsWith("{")).map((line) => JSON.parse(line));
}

/** Maps each binary to the path Cargo reports for it, wherever `target/` is. */
export function executablePaths(stdout) {
  const paths = Object.fromEntries(messages(stdout)
    .filter(({ reason, executable, target }) =>
      reason === "compiler-artifact" && executable && target.kind.includes("bin"))
    .map(({ executable, target }) => [target.name, executable]));
  const missing = GENERATION_BINARIES.filter((name) => !paths[name]);
  if (missing.length > 0) throw new Error(`cargo build did not report ${missing.join(", ")}`);
  return paths;
}

const compilerErrors = (stdout) => messages(stdout)
  .filter(({ reason, message }) => reason === "compiler-message" && message.level === "error")
  .map(({ message }) => message.rendered)
  .join("");

export async function buildGenerationBinaries({ cwd, env }) {
  return executablePaths(await runCommand("cargo", [
    "build", "--locked", "--message-format=json", "-p", "ticketry-dev-tools",
    ...GENERATION_BINARIES.flatMap((name) => ["--bin", name]),
  ], { cwd, env, describeFailure: compilerErrors }));
}
