import test from 'node:test';
import assert from 'node:assert/strict';
import Ajv from 'ajv';
import { areaResultSchema } from './area-result.mjs';

export const unchanged = {
  status: 'unchanged', filesChanged: [], subFeatures: { added: [], updated: [], removed: [] },
  casesChanged: { added: [], updated: [] }, suiteRun: { command: 'bun run e2e --feature settings', outcome: 'passed' },
  suspectedDefects: [], unreachablePaths: [], crossAreaFindings: [], requestedSharedFileChanges: [],
};
test('area result accepts complete unchanged evidence and rejects partial or invented results', () => {
  const validate = new Ajv().compile(areaResultSchema);
  assert.equal(validate(unchanged), true);
  assert.equal(validate({ status: 'unchanged' }), false);
  assert.equal(validate({ ...unchanged, status: 'complete' }), false);
  assert.equal(validate({ ...unchanged, suspectedDefects: [{ description: 'broken' }] }), false);
  assert.equal(validate({ ...unchanged, extra: true }), false);
});
