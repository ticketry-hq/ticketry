import path from "node:path";
import { fileURLToPath } from "node:url";

import { runCommand } from "../../scripts/e2e-verify/web-process.mjs";
import { resolveTauriCliPath } from "./desktop-dev.mjs";
import { resolveEditionBuild } from "./edition-build-policy.mjs";
import { phoneTauriEnvironment, runUntilStopped, studioRoot } from "./phone-dev.mjs";

const bundle = path.join(studioRoot, "src-tauri/target/debug/bundle/macos/Ticketry Phone.app");

/** The page first: Tauri compiles `dist-phone` into the app. */
export function phoneBuildCommands(tauriCli) {
  return [
    ["bun", "run", "phone:page:build"],
    [process.execPath, tauriCli, "build", "--debug", "--ci"],
  ];
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await runUntilStopped(async (signal) => {
    console.log(resolveEditionBuild().description);
    const options = { cwd: studioRoot, env: phoneTauriEnvironment(), log: process.stdout, signal };
    for (const command of phoneBuildCommands(resolveTauriCliPath())) await runCommand(command, options);
    console.log(`Built ${bundle}`);
  });
}
