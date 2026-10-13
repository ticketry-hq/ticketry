import test from 'node:test';
import assert from 'node:assert/strict';
import { parseArguments } from './arguments.mjs';

test('selected feature flags preserve order and configuration defaults', () => {
  assert.deepEqual(parseArguments(['--feature', 'settings', '--feature', 'terminal']), {
    features: ['settings', 'terminal'], concurrency: 3, model: undefined,
    effort: undefined, agentTimeoutMs: 2700000,
  });
});

test('agent timeout rejects durations Node would clamp to one millisecond', () => {
  assert.throws(() => parseArguments(['--feature','settings','--agent-timeout','40000']), /agent-timeout.*maximum/);
  assert.equal(parseArguments(['--feature','settings','--agent-timeout','35791']).agentTimeoutMs,2147460000);
});

test('explicit options use timeout minutes and reject invalid CLI inputs', () => {
  assert.deepEqual(parseArguments(['--feature', 'settings', '--concurrency', '2', '--model', 'custom', '--effort', 'high', '--agent-timeout', '0.5']), {
    features: ['settings'], concurrency: 2, model: 'custom', effort: 'high', agentTimeoutMs: 30000,
  });
  for (const argv of [ ['--feature'], ['--dry-run'], ['--feature', 'x', '--concurrency', '1.5'], ['--feature', 'x', '--agent-timeout', '0']]) assert.throws(() => parseArguments(argv));
});

test('omitting --feature selects a full sweep', () => {
  assert.deepEqual(parseArguments([]).features, []);
});
