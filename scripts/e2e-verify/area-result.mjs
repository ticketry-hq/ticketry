const strings = { type: 'array', items: { type: 'string' } };
const object = properties => ({ type: 'object', additionalProperties: false, required: Object.keys(properties), properties });
const rows = properties => ({ type: 'array', items: object(Object.fromEntries(properties.map(name => [name, { type: 'string' }]))) });

/** The complete, strict output contract supplied to codex exec. */
export const areaResultSchema = object({
  status: { type: 'string', enum: ['updated', 'unchanged', 'incomplete'] },
  filesChanged: rows(['path', 'reason']),
  subFeatures: object({ added: strings, updated: strings, removed: strings }),
  casesChanged: object({ added: strings, updated: strings }),
  suiteRun: object({ command: { type: 'string' }, outcome: { type: 'string', enum: ['passed', 'failed', 'not-run'] } }),
  suspectedDefects: rows(['description', 'evidence']),
  unreachablePaths: rows(['path', 'reason']),
  crossAreaFindings: rows(['area', 'description', 'evidence']),
  requestedSharedFileChanges: rows(['path', 'reason']),
});
