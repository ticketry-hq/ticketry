import test from 'node:test';
import assert from 'node:assert/strict';
import { renderAreaPrompt } from './area-prompt.mjs';

test('area prompt provides assigned isolation, change signal and enforceable editing rules', () => {
  const prompt = renderAreaPrompt({
    area: { id: 'settings', entryPath: 'docs/feature-map/settings.md', suitePaths: ['studio/e2e/settings.spec.ts'], surfaces: ['web', 'desktop'], suiteCommand: 'bun run suite --feature settings' },
    writeSet: ['docs/feature-map/settings.md', 'studio/e2e/settings.spec.ts', '.ticketry-dev/run/settings/'],
    changeSignal: { changedSinceEntryCommit: ['studio/src/features/settings/Editor.tsx'], uncommitted: [] },
    web: { url: 'http://127.0.0.1:45111', adapterUrl: 'http://127.0.0.1:45112' },
    desktop: { status: 'unavailable', reason: 'desktop build unavailable' },
    env: { TICKETRY_E2E_FRONTEND_PORT: '45111', TICKETRY_E2E_ADAPTER_PORT: '45112', TICKETRY_E2E_ARTIFACT_DIR: '/tmp/settings-artifacts' },
    preexisting: ['docs/feature-map/settings.md'], scratchDir: '.ticketry-dev/run/settings/',
  });
  for (const text of ['45111', '45112', '/tmp/settings-artifacts', 'settings.spec.ts', 'Editor.tsx', 'desktop build unavailable', 'docs/feature-map/README.md', 'no commit', 'no stash', 'Never edit product code', '5174', 'fixme', 'Do not delete', 'requestedSharedFileChanges']) assert.ok(prompt.includes(text), text);
});

test('browser exploration connects to the assigned external browser and requires current evidence', () => {
  const prompt = renderAreaPrompt({
    area: { id: 'settings', entryPath: 'docs/feature-map/settings.md', suitePaths: [], surfaces: ['browser'] },
    writeSet: ['docs/feature-map/settings.md'], scratchDir: '/tmp/run/settings',
    web: { url: 'http://127.0.0.1:45111', browserEndpoint: 'ws://127.0.0.1:45113/browser/assigned' },
  });
  for (const instruction of ['chromium.connect', 'ws://127.0.0.1:45113/browser/assigned', "target repository's Playwright", 'Do not launch Chromium inside the sandbox', 'sourceChanged', 'Earlier runs', 'current run']) assert.ok(prompt.includes(instruction), instruction);
});

test('desktop-only exclusions receive comparison instructions without an impossible browser command', () => {
  const prompt = renderAreaPrompt({
    area: { id: 'voice-transcription', entryPath: 'docs/feature-map/voice-transcription.md', suitePaths: [], surfaces: ['desktop'], manual: true, suite: { exclusion: 'desktop-only', reason: 'Handy hardware integration' } },
    writeSet: ['docs/feature-map/voice-transcription.md'], scratchDir: '/tmp/voice',
  });
  assert.ok(prompt.includes('No runnable browser suite: Handy hardware integration'));
  assert.ok(!prompt.includes('--feature voice-transcription'));
});
