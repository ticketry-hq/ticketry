import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { writeFeatureResults } from './report.mjs';

test('source-drifted reports invalidate machine and coverage evidence while retaining raw passes', () => {
  const root = mkdtempSync(join(tmpdir(), 'feature-source-drift-'));
  try {
    const runDirectory = join(root, '.ticketry-dev/e2e-results', 'drifted');
    const artifactDirectory = join(runDirectory, 'pilot');
    const suitePath = 'studio/e2e/features/pilot.spec.ts';
    const registry = { features: [{
      id: 'pilot', suitePath, profile: 'first-run',
      cases: [{ ids: ['works'], tags: ['@case-works'], title: 'Works' }],
      coverage: {
        columns: ['Sub-feature', 'Success', 'Persistence'],
        rows: [{ id: 'pilot-action', cells: ['@case-works', '@case-works'] }],
      },
    }] };
    const manifest = {
      runId: 'drifted', revision: 'revision', sourceChanged: true,
      selection: { featureIds: ['pilot'], caseIds: ['works'], complete: true },
      invocations: [{
        id: 'pilot', featureId: 'pilot', caseIds: ['works'], file: suitePath,
        project: 'first-run', artifactDirectory, exitCode: 0, cleanup: { clean: true },
      }],
    };
    mkdirSync(artifactDirectory, { recursive: true });
    writeFileSync(join(artifactDirectory, 'results.json'), JSON.stringify({ suites: [{
      file: suitePath, tags: ['@feature-pilot'], specs: [{
        title: 'Works', tags: ['@case-works'],
        tests: [{ projectName: 'first-run', results: [{ status: 'passed', retry: 0 }] }],
      }],
    }] }));

    const result = writeFeatureResults({ runDirectory, manifest, registry, repositoryRoot: root });
    const machine = JSON.parse(readFileSync(join(runDirectory, 'results.json'), 'utf8'));
    const summary = readFileSync(join(runDirectory, 'summary.md'), 'utf8');
    assert.equal(result.verified, false);
    assert.equal(result.successful, false);
    assert.equal(machine.cases[0].status, 'invalidated');
    assert.deepEqual(machine.cases[0].evidenceProblems, ['Revision inputs changed during browser execution']);
    assert.equal(machine.features[0].status, 'invalidated');
    assert.equal(machine.features[0].passed, 0);
    assert.deepEqual(machine.totals, { passed: 1, failed: 0, skipped: 0, flaky: 0, tests: 1 });
    assert.match(summary, /\| pilot \| 0\/1 \| invalidated \|/);
    assert.match(summary, /\| pilot-action \| @case-works \*\*invalidated\*\* \| @case-works \*\*invalidated\*\* \|/);
    assert.match(summary, /\| pilot \/ `works` \| invalidated \|/);
    assert.doesNotMatch(summary, /@case-works \*\*verified\*\*/);
    assert.match(summary, /Playwright totals: 1 passed, 0 failed, 0 skipped, 0 flaky/);
    assert.match(summary, /Revision inputs changed during browser execution/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
