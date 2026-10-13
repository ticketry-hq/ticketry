import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';
import { preflight, checkContracts } from './preflight.mjs';

test('preflight runs installed interfaces and preserves baseline findings before agents', async () => {
  const root = mkdtempSync(join(tmpdir(), 'verify-preflight-'));
  const oldPath = process.env.PATH;
  try {
    mkdirSync(join(root, 'bin'));
    mkdirSync(join(root, 'docs/feature-map'), { recursive: true });
    mkdirSync(join(root, 'studio/src/test/feature-map'), { recursive: true });
    mkdirSync(join(root, 'studio/node_modules/playwright'), { recursive: true });
    writeFileSync(join(root, 'docs/feature-map/README.md'), '# Map');
    for (const name of ['checkFeatureMap.ts', 'checkFeatureSuites.mjs']) writeFileSync(join(root, 'studio/src/test/feature-map', name), '');
    const browser = join(root, 'chromium'); writeFileSync(browser, 'browser');
    writeFileSync(join(root, 'studio/node_modules/playwright/index.js'), `exports.chromium={executablePath:()=>${JSON.stringify(browser)}};`);
    for (const name of ['codex', 'tmux']) writeFileSync(join(root, 'bin', name), '#!/bin/sh\nexit 0\n', { mode: 0o755 });
    writeFileSync(join(root, 'bin/bun'), '#!/bin/sh\nif [ "$1" = "--version" ]; then exit 0; fi\necho \'{"mapViolations":[{"code":"coverage"}],"counterpartGaps":[{"rule":7}]}\'\n', { mode: 0o755 });
    process.env.PATH = `${join(root, 'bin')}:${oldPath}`;
    execFileSync('git', ['init', '-q', root]);
    assert.deepEqual(await preflight({ repoDir: root }), { mapViolations: [{ code: 'coverage' }], counterpartGaps: [{ rule: 7 }] });
    rmSync(join(root, 'docs/feature-map/README.md'));
    await assert.rejects(checkContracts(root), /docs\/feature-map\/README.md/);
  } finally { process.env.PATH = oldPath; rmSync(root, { recursive: true, force: true }); }
});
