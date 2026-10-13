import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { stageNativeGhosttyResources } from '../../studio/scripts/desktop-acceptance-build.mjs';

const repositoryRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
export function createDesktopInstallation({ installationBase = '/private/tmp', binary, hookBinary, tmux,
  stageResources = stageNativeGhosttyResources }) {
  const root = mkdtempSync(path.join(installationBase, 'ticketry-desktop-slot-'));
  try {
  const dataDirectory = path.join(root, 'data');
  const applicationDirectory = path.join(root, 'app');
  const tmuxDirectory = path.join(root, 'tmux');
  for (const directory of [dataDirectory, applicationDirectory, tmuxDirectory, path.join(root, 'bin'), path.join(root, 'runtime-temp')]) mkdirSync(directory);
  const installedBinary = path.join(applicationDirectory, 'ticketry');
  copyFileSync(binary, installedBinary);
  copyFileSync(hookBinary, path.join(applicationDirectory, 'ticketry-hook'));
  chmodSync(installedBinary, 0o755);
  chmodSync(path.join(applicationDirectory, 'ticketry-hook'), 0o755);
  stageResources(applicationDirectory);
  const codex = path.join(root, 'bin', 'codex');
  const quote = (value) => "'" + value.replaceAll("'", "'\"'\"'") + "'";
  const fixture = path.join(repositoryRoot, 'studio/scripts/desktop-acceptance-provider.mjs');
  writeFileSync(codex, `#!/bin/sh\nexec ${quote(process.execPath)} ${quote(fixture)} ${quote(root)} "$@"\n`, { mode: 0o755 });
  writeFileSync(path.join(dataDirectory, 'approved-executables.json'), JSON.stringify({ tools: [
    { tool: 'codex', path: codex }, { tool: 'tmux', path: tmux },
  ] }));
  return { root, dataDirectory, tmuxDirectory, binary: installedBinary,
    environment: { MUXED_DATA_DIR: dataDirectory, TICKETRY_DATA_DIR: dataDirectory, TICKETRY_PRODUCT_DATA_DIR: dataDirectory, MUXED_FORCE_SQLITE: 'true', MUXED_TMUX_SOCKET: 'ticketry-e2e',
      TMUX_TMPDIR: tmuxDirectory, TMPDIR: path.join(root, 'runtime-temp'), CODEX_HOME: path.join(root, 'codex-settings'),
      MUXED_DEVELOPMENT_LOG_PATH: path.join(root, 'ticketry.log') } };
  } catch (error) { rmSync(root, { recursive: true, force: true }); throw error; }
}
export function findTmux() {
  return process.env.TICKETRY_DESKTOP_ACCEPTANCE_TMUX
    ?? ['/opt/homebrew/bin/tmux', '/usr/local/bin/tmux', '/usr/bin/tmux'].find(existsSync);
}
