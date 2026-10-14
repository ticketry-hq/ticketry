import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, resolve } from 'node:path';
import { deriveFeatureRegistry } from '../../src/test/feature-map/featureSuites.mjs';
import { validateFeatureSuites } from '../../src/test/feature-map/checkFeatureSuites.mjs';
import { selectFeatures, planInvocations } from './selection.mjs';
import { analyzeFeatureResults } from './results.mjs';

function fixture(t, { empty = true } = {}) {
  const root = mkdtempSync(resolve(tmpdir(), 'ticketry-complete-map-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const write = (path, source) => {
    mkdirSync(dirname(resolve(root, path)), { recursive: true });
    writeFileSync(resolve(root, path), source);
  };
  for (const [id, editions, body] of [
    ['welcome', 'pocock, core', "test('Welcome', { tag: '@case-welcome' }, () => {});"],
    ['updates', 'pocock, core', empty ? '' : "test('Updates', { tag: '@case-updates' }, () => {});"],
    ['planning', 'core', "test('Planning', { tag: ['@case-planning', '@edition-core'] }, () => {});"],
  ]) {
    const cell = body ? `@case-${id}` : 'n/a: No browser interaction';
    write(`docs/feature-map/${id}.md`, `# ${id}\nSurfaces: browser\nEditions: ${editions}\n\n## Sub-features\n- ${id}-open${id === 'planning' ? ' (core)' : ''}: Open\n\n## End-to-end suite\nSuite: studio/e2e/features/${id}.spec.ts\n\n| Sub-feature | Success | Cancel | Error | Empty | Entry points | Persistence |\n| --- | --- | --- | --- | --- | --- | --- |\n| ${id}-open | ${Array(6).fill(cell).join(' | ')} |\n`);
    write(`studio/e2e/features/${id}.spec.ts`, `featureSuite('${id}', { profile: 'first-run' }, () => { ${body} });`);
  }
  write('docs/feature-map/native.md', '# Native\nSurfaces: desktop\nEditions: pocock, core\n\n## End-to-end suite\nSuite: excluded (desktop-only): Native renderer\n');
  const registry = deriveFeatureRegistry(resolve(root, 'docs/feature-map'), resolve(root, 'studio/e2e'), root);
  return { registry, existing: new Set(registry.browserSpecs) };
}

// These reports exercise the evidence parser contract; they are not browser proof.
function evidence(registry, selection, edition) {
  const invocations = planInvocations(selection).map(plan => ({ ...plan, exitCode: 0, cleanup: { clean: true } }));
  const reports = Object.fromEntries(invocations.map(plan => [plan.id, { suites: [{
    file: plan.file, tags: [`@feature-${plan.featureId}`],
    specs: registry.features.find(feature => feature.id === plan.featureId).cases
      .filter(item => plan.caseIds.includes(item.ids[0])).map(item => ({
        title: item.title, tags: item.tags,
        tests: [{ projectName: plan.project, results: [{ status: 'passed', retry: 0 }] }],
      })),
  }] }]));
  return { registry, reports, manifest: { edition: { edition }, invocations, selection: {
    featureIds: selection.features.map(feature => feature.id), caseIds: selection.cases.map(item => item.id),
    complete: selection.complete, skippedByEdition: selection.skippedByEdition,
  } } };
}

test('derive/check/select/analyze cannot certify a map containing an empty mapped suite', t => {
  const { registry, existing } = fixture(t);
  assert.equal(registry.features.find(feature => feature.id === 'updates').cases.length, 0);
  assert(validateFeatureSuites(registry, existing).some(row => row.path === 'studio/e2e/features/updates.spec.ts' && /zero cases/.test(row.message)));
  assert.throws(() => selectFeatures(registry, []), /No matching cases for required feature: updates/);
  // Reproduce the old planner's dropped feature to check the reporter independently.
  const selection = selectFeatures(registry, ['welcome']);
  selection.complete = true;
  const result = analyzeFeatureResults(evidence(registry, selection, 'pocock'));
  assert.equal(result.verified, false);
  assert.equal(result.successful, false);
  assert(result.problems.some(problem => /Complete-map.*updates/.test(problem)));
});

test('complete maps retain legal manual and edition exclusions in both builds', t => {
  const { registry, existing } = fixture(t, { empty: false });
  assert.deepEqual(validateFeatureSuites(registry, existing), []);
  for (const edition of ['pocock', 'core']) {
    const selection = selectFeatures(registry, [], { edition });
    const result = analyzeFeatureResults(evidence(registry, selection, edition));
    assert.equal(result.verified, true);
    assert.deepEqual(result.problems, []);
    assert.equal(result.features.find(feature => feature.id === 'native').status, 'excluded');
    assert.equal(result.features.find(feature => feature.id === 'planning').status, edition === 'core' ? 'verified' : 'not in edition');
  }
  // An empty suite outside this build still fails drift, but is legally omitted
  // by the edition-aware planner and evidence reconciliation.
  const outside = fixture(t);
  outside.registry.features.find(feature => feature.id === 'updates').editions = ['core'];
  assert(validateFeatureSuites(outside.registry, outside.existing).some(row => /zero cases/.test(row.message)));
  const selection = selectFeatures(outside.registry, [], { edition: 'pocock' });
  assert.equal(analyzeFeatureResults(evidence(outside.registry, selection, 'pocock')).verified, true);
});

test('complete-map reconciliation rejects omitted cases and forged edition skips', t => {
  const { registry } = fixture(t, { empty: false });
  for (const skippedByEdition of [
    { features: [], cases: [] },
    { features: ['updates'], cases: ['updates'] },
  ]) {
    const selection = selectFeatures(registry, ['welcome']);
    selection.complete = true;
    selection.skippedByEdition = skippedByEdition;
    const result = analyzeFeatureResults(evidence(registry, selection, 'pocock'));
    assert.equal(result.verified, false);
    assert(result.problems.some(problem => /Complete-map.*updates/.test(problem)));
  }
  const welcome = registry.features.find(feature => feature.id === 'welcome');
  welcome.cases.push({ title: 'Core detail', tags: ['@case-core-detail'], ids: ['core-detail'], editionTags: ['@edition-core'] });
  const pocock = selectFeatures(registry, [], { edition: 'pocock' });
  assert.deepEqual(pocock.skippedByEdition.cases, ['core-detail']);
  assert.equal(analyzeFeatureResults(evidence(registry, pocock, 'pocock')).verified, true);
  // A partial feature's passing case must not hide its omitted sibling in core.
  const core = selectFeatures(registry, ['--grep', '^(?!.*Core detail)'], { edition: 'core' });
  core.complete = true;
  const result = analyzeFeatureResults(evidence(registry, core, 'core'));
  assert.equal(result.verified, false);
  assert(result.problems.some(problem => /Complete-map.*welcome/.test(problem)));
});

test('unfiltered selection refuses an eligible feature with only core cases in Pocock', t => {
  const { registry } = fixture(t, { empty: false });
  registry.features.find(feature => feature.id === 'updates').cases[0].editionTags = ['@edition-core'];
  assert.throws(() => selectFeatures(registry, []), /No matching cases for required feature: updates/);
  assert.equal(selectFeatures(registry, [], { edition: 'core' }).complete, true);
});
