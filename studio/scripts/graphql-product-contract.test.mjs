import assert from "node:assert/strict";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { assertGraphqlProductContract } from "./graphql-product-contract.mjs";

const sourceRoot = fileURLToPath(new URL("../src/", import.meta.url));
const schemaPath = join(sourceRoot, "graphql-foundation/generated/schema.graphql");

test("generated pipeline reads are accepted with the product's existing mutations", async () => {
  await assertGraphqlProductContract({ schemaPath, sourceRoot });
});

test("Merge turns and pipeline writes remain outside the public product graph", async () => {
  const scratch = await mkdtemp(join(tmpdir(), "ticketry-pipeline-contract-"));
  const source = await readFile(schemaPath, "utf8");
  try {
    for (const [root, field] of [["Query", "mergeTurns"], ["Mutation", "stagePipelineRunsUpdate"]]) {
      const altered = join(scratch, `${root}.graphql`);
      await writeFile(altered, `${source}\nextend type ${root} { ${field}: String }\n`);
      await assert.rejects(assertGraphqlProductContract({ schemaPath: altered, sourceRoot }), new RegExp(`unexpected: ${field}`));
    }
  } finally {
    await rm(scratch, { recursive: true, force: true });
  }
});
