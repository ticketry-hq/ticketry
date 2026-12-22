import { readFile } from "node:fs/promises";
import { join } from "node:path";

/**
 * Answers `codex debug models` from the test's `models.json`, which maps each
 * model name to its reasoning levels. Without that file the command fails, as
 * a signed-out Codex does.
 */
export async function printModels(root) {
  const models = JSON.parse(await readFile(join(root, "models.json"), "utf8"));
  console.log(JSON.stringify({
    models: Object.entries(models).map(([slug, efforts]) => ({
      slug,
      visibility: "list",
      supported_reasoning_levels: efforts.map((effort) => ({ effort, description: effort })),
    })),
  }));
}
