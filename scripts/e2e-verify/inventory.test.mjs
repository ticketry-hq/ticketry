import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { loadInventory, selectAreas } from './inventory.mjs';

test('inventory adapts delivered registry and map prose without a second registry', async t => {
  const repo = await mkdtemp(join(tmpdir(), 'sweep-inventory-'));
  t.after(() => rm(repo, { recursive: true, force: true }));
  await mkdir(join(repo, 'studio/src/test/feature-map'), { recursive: true });
  await mkdir(join(repo, 'docs/feature-map'), { recursive: true });
  await writeFile(join(repo, 'studio/src/test/feature-map/featureSuites.mjs'), `export function deriveFeatureRegistry() { return { features: [{ id: 'settings', path: 'docs/feature-map/settings.md', suitePath: 'studio/e2e/features/settings.spec.ts', subFeatures: ['save'] }, {id:'native', path:'docs/feature-map/native.md', suite: {exclusion:'manual',reason:'OS dialog'}}] }; }`);
  await writeFile(join(repo, 'studio/src/test/feature-map/markdown.mjs'), `export function markdownLinks(source){return [...source.matchAll(/\\]\\(([^)]+)\\)/g)].map(match=>match[1]);} export function linkPath(link){return decodeURIComponent(link.split('#')[0]);}`);
  await writeFile(join(repo, 'docs/feature-map/settings.md'), '# Settings\nSurfaces: browser, desktop\n\n## Relevant code\n- `studio/src/features/settings:12-14`: source with `fieldName` and `GET /status`\n- [Planning source](../../studio/src/features/sprints/planning#details)\n- [Spaced path](../../studio/src/a%20folder/file.ts)\n\n## Gotchas\n- `other/path`\n');
  await writeFile(join(repo, 'docs/feature-map/native.md'), '# Native\nSurfaces: manual\n\n## Relevant code\n- `studio/src/native`\n');
  const areas = await loadInventory(repo);
  assert.deepEqual(areas[0].surfaces, ['browser', 'desktop']);
  assert.deepEqual(areas[0].relevantCode, ['studio/src/features/settings','studio/src/features/sprints/planning','studio/src/a folder/file.ts']);
  assert.deepEqual(areas[0].suitePaths, ['studio/e2e/features/settings.spec.ts']);
  assert.deepEqual(areas[0].selection, { specFiles: ['studio/e2e/features/settings.spec.ts'], tags: ['@feature-settings'] });
  assert.equal(areas[1].manual, true);
  assert.deepEqual(selectAreas(areas, ['native', 'settings']).map(area => area.id), ['native', 'settings']);
  assert.throws(() => selectAreas(areas, ['missing']), /Unknown area.*missing/);
});

test('full inventory schedules each unmapped folder with its conventional entry and suite', async () => {
  const { expandFullInventory } = await import('./inventory.mjs');
  const original = [{ id: 'settings', entryPath: 'docs/feature-map/settings.md', suitePaths: [], selection: { specFiles: [], tags: [] } }];
  const result = await expandFullInventory('/unused', original, { mapViolations: [
    { code: 'coverage', path: 'studio/src/features/projectSettings', message: 'Code area is neither mapped nor excluded with a reason' },
    { code: 'coverage', path: 'studio/src/features/search_panel', message: 'Code area is neither mapped nor excluded with a reason' },
    { code: 'path', path: 'studio/src/features/removed', message: 'Missing repository path' },
  ], counterpartGaps: [] });
  assert.deepEqual(result.newAreas, ['project-settings', 'search-panel']);
  assert.equal(result.areas.length, 3);
  assert.deepEqual(result.areas[1].suitePaths, ['studio/e2e/features/project-settings.spec.ts']);
  assert.equal(result.areas[1].entryPath, 'docs/feature-map/project-settings.md');
  assert.equal(result.areas[1].unmappedFolder, 'studio/src/features/projectSettings');
  assert.deepEqual(result.areas[1].relevantCode, ['studio/src/features/projectSettings']);
  assert.deepEqual(result.areas[1].selection, { specFiles: ['studio/e2e/features/project-settings.spec.ts'], tags: ['@feature-project-settings'] });
  assert.equal(original.length, 1);
});

test('orphan suites go to their named mapped or discovered area, otherwise the reconciler', async t => {
  const { expandFullInventory } = await import('./inventory.mjs');
  const repo = await mkdtemp(join(tmpdir(), 'sweep-orphans-'));
  t.after(() => rm(repo, { recursive: true, force: true }));
  await mkdir(join(repo, 'studio/src/test/feature-map'), { recursive: true });
  await writeFile(join(repo, 'studio/src/test/feature-map/featureSuites.mjs'), `export function deriveFeatureRegistry() { return { suites: [
    {path:'studio/e2e/features/settings-orphan.spec.ts',declarations:[{id:'settings'}]},
    {path:'studio/e2e/features/search.spec.ts',declarations:[{id:'search'}]},
    {path:'studio/e2e/features/unknown.spec.ts',declarations:[{id:'unknown'}]}
  ] }; }`);
  const original = [{ id: 'settings', entryPath: 'docs/feature-map/settings.md', suitePaths: [], selection: { specFiles: [], tags: [] } }];
  const result = await expandFullInventory(repo, original, {
    mapViolations: [{ code: 'coverage', path: 'studio/src/features/search' }],
    counterpartGaps: [
      { rule: 2, path: 'studio/e2e/features/settings-orphan.spec.ts', message: 'orphan suite settings-orphan; missing map entry' },
      { rule: 2, path: 'studio/e2e/features/search.spec.ts', message: 'orphan suite search; missing map entry' },
      { rule: 2, path: 'studio/e2e/features/unknown.spec.ts', message: 'orphan suite unknown; missing map entry' },
      { rule: 2, path: 'studio/e2e/features/other.spec.ts', message: 'extra suite owners: duplicate' },
      { rule: 1, path: 'docs/feature-map/missing.md', message: 'missing suite file' },
    ],
  });
  assert.deepEqual(result.orphanSuites, [
    { path: 'studio/e2e/features/settings-orphan.spec.ts', areaId: 'settings' },
    { path: 'studio/e2e/features/search.spec.ts', areaId: 'search' },
    { path: 'studio/e2e/features/unknown.spec.ts', areaId: null },
  ]);
  assert.deepEqual(result.areas[0].suitePaths, ['studio/e2e/features/settings-orphan.spec.ts']);
  assert.deepEqual(result.areas[0].selection.specFiles, ['studio/e2e/features/settings-orphan.spec.ts']);
  assert.deepEqual(result.areas[1].suitePaths, ['studio/e2e/features/search.spec.ts']);
  assert.deepEqual(original[0].suitePaths, []);
});

test('unmapped folders with a conflicting area id fail before overlapping assignments', async () => {
  const { expandFullInventory } = await import('./inventory.mjs');
  await assert.rejects(expandFullInventory('/unused', [], { mapViolations: [
    { code: 'coverage', path: 'studio/src/features/terminal' },
    { code: 'coverage', path: 'studio/src-tauri/src/terminal' },
  ], counterpartGaps: [] }), /Conflicting new area id: terminal/);
});

test('the actual map schedules only the requested edition and retains desktop-only exploration', async () => {
  const { fileURLToPath } = await import('node:url');
  const repo = fileURLToPath(new URL('../../', import.meta.url));
  const { selectSweepInventory } = await import('./inventory.mjs');
  const inventory = await loadInventory(repo);
  const pocock = selectSweepInventory(inventory, { edition: 'pocock' });
  assert.ok(pocock.skipped.some(area => area.id === 'epic-planning'));
  assert.ok(!pocock.areas.some(area => area.id === 'epic-planning'));
  assert.throws(() => selectSweepInventory(inventory, { edition: 'pocock', features: ['epic-planning'] }), /core/);
  const core = selectSweepInventory(inventory, { edition: 'core' });
  assert.ok(core.areas.some(area => area.id === 'epic-planning' && !area.manual));
  assert.ok(core.areas.some(area => area.id === 'voice-transcription' && !area.manual && area.exclusion === 'desktop-only'));
});
