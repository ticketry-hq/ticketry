import test from 'node:test';
import assert from 'node:assert/strict';
import { runSweep } from './orchestrator.mjs';
import { fullSweepFixture } from './full-sweep-fixture.mjs';

test('unreadable post-repair inventory remains a gap while Studio verification runs', async t => {
  const f = await fullSweepFixture(t, { count: 1 });
  const original = f.services.loadInventory;
  let reads = 0;
  f.services.loadInventory = async () => {
    if (++reads > 1) throw new Error('Remaining malformed map entry');
    return original();
  };
  const out = await runSweep([], f);
  assert.equal(out.exitCode, 1);
  assert.equal(out.report.fullVerification.studioTest.status, 'passed');
  assert.ok(out.report.verification.some(row => /Remaining malformed/.test(row.error)));
});
