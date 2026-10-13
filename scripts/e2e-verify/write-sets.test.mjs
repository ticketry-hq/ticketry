import test from 'node:test';
import assert from 'node:assert/strict';
import { computeWriteSets } from './write-sets.mjs';

test('each selected area owns only its entry, suites and scratch directory', () => {
  const areas = computeWriteSets([{ id: 'settings', entryPath: 'docs/settings.md', suitePaths: ['studio/settings.spec.ts'] }], '.ticketry-dev/e2e-verify/run');
  assert.equal(areas[0].scratchDir, '.ticketry-dev/e2e-verify/run/areas/settings/scratch');
  assert.deepEqual(areas[0].writeSet, ['docs/settings.md', 'studio/settings.spec.ts', '.ticketry-dev/e2e-verify/run/areas/settings/scratch/']);
  assert.throws(() => computeWriteSets([
    {id:'a',entryPath:'docs/a.md',suitePaths:['studio/shared.spec.ts']},
    {id:'b',entryPath:'docs/b.md',suitePaths:['studio/shared.spec.ts']},
  ], '.ticketry-dev/e2e-verify/run'), /Overlapping write sets.*studio\/shared/);
});

test('write sets reject traversals and directory intersections', () => {
  assert.throws(() => computeWriteSets([{id:'a',entryPath:'../outside.md',suitePaths:[]}], 'runs/one'), /Invalid relative/);
  assert.throws(() => computeWriteSets([
    {id:'a',entryPath:'docs/a.md',suitePaths:['studio/e2e']},
    {id:'b',entryPath:'docs/b.md',suitePaths:['studio/e2e/b.spec.ts']},
  ], 'runs/one'), /Overlapping/);
});
