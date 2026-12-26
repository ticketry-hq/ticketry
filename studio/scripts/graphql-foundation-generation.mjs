import { mkdir } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";
import { allFinished, runCommand } from "./bounded-command.mjs";
import { buildGenerationBinaries } from "./generation-binaries.mjs";
import { generateTerminalEntities } from "./terminal-entity-generation.mjs";
import { generateExecutionEntities } from "./execution-entity-generation.mjs";
import { generateSprintEntity } from "./sprint-entity-generation.mjs";
import { generateStudioTypedDocuments } from "./typed-document-generation.mjs";

export const studioRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");

const commandOptions = {
  cwd: join(studioRoot, "src-tauri"),
  env: {
    ...process.env,
    TAURI_CONFIG: JSON.stringify({ bundle: { externalBin: [], resources: [] } }),
  },
};

// Built once per process: a second generation checks the output, not Cargo.
let builtBinaries;
const generationBinaries = () => (builtBinaries ??= buildGenerationBinaries(commandOptions));

async function generateEntities({ prepare, databasePath, outputDirectory, options }) {
  await runCommand(prepare, [databasePath], commandOptions);
  await runCommand("sea-orm-cli", [
    "generate", "entity",
    "--database-url", `sqlite://${databasePath}`,
    "--output-dir", outputDirectory,
    "--entity-format", "dense",
    "--seaography",
    "--with-prelude", "none",
    ...options,
  ], commandOptions);
}

/** Entities for a few tables, which `refine` turns into checked-in modules. */
async function generateRefinedEntities({ prepare, name, tables, refine, outputRoot }) {
  const rawDirectory = join(outputRoot, `raw-${name}-entities`);
  await generateEntities({
    prepare,
    databasePath: join(outputRoot, `${name}-generation.sqlite3`),
    outputDirectory: rawDirectory,
    options: ["--tables", tables.join(","), "--banner-version", "off"],
  });
  await refine({ rawDirectory, outputRoot });
}

export async function generateFoundationArtifacts(outputRoot) {
  const schemaPath = join(outputRoot, "schema.graphql");
  await mkdir(outputRoot, { recursive: true });
  const binaries = await generationBinaries();

  await allFinished([
    generateEntities({
      prepare: binaries.prepare_foundation_generation_db,
      databasePath: join(outputRoot, "generation.sqlite3"),
      outputDirectory: join(outputRoot, "entities"),
      options: [],
    }),
    generateRefinedEntities({
      prepare: binaries.prepare_terminal_generation_db,
      name: "terminal",
      tables: ["agent_runs", "agent_terminal_sessions"],
      refine: generateTerminalEntities,
      outputRoot,
    }),
    generateRefinedEntities({
      prepare: binaries.prepare_execution_generation_db,
      name: "execution",
      tables: ["graph_runs", "launched_tasks", "worktracker_project", "worktracker_issue", "agent_runs"],
      refine: generateExecutionEntities,
      outputRoot,
    }),
    generateRefinedEntities({
      prepare: binaries.prepare_sprint_generation_db,
      name: "sprint",
      tables: ["worktracker_sprint"],
      refine: generateSprintEntity,
      outputRoot,
    }),
    runCommand(binaries.export_foundation_schema, [schemaPath], commandOptions),
    runCommand(binaries.export_foundation_bindings, [join(outputRoot, "taurpc.ts")], commandOptions),
  ]);
  await generateStudioTypedDocuments({
    schemaPath,
    sourceRoot: join(studioRoot, "src"),
    outputRoot: join(outputRoot, "typed-documents"),
  });
}
