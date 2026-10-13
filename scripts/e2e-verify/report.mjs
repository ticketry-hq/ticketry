import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import Ajv from 'ajv';
import { areaResultSchema } from './area-result.mjs';

const validResult = new Ajv().compile(areaResultSchema);

const list = value => Array.isArray(value) ? value : [];
const has = value => list(value).length > 0;

/** Exit 0 is reserved for verified work without unresolved gaps. */
export function determineExitCode(report) {
  if (report.interrupted) return report.signal === 'SIGTERM' ? 143 : 130;
  if (report.abortReason || has(report.guard?.fatal) || has(report.guard?.violations)) return 2;
  if (report.scope?.kind !== 'full') return 1;
  const full = report.fullVerification;
  if (!full?.suite || full.suite.exitCode !== 0 || full.suite.complete !== true || full.suite.filtered !== false || verificationHasGap(full.suite)) return 1;
  if (full.studioTest?.status !== 'passed' || full.studioTest.exitCode !== 0 || full.studioTest.error || full.studioTest.timedOut) return 1;
  if (report.reconciliation?.status !== 'complete' || !report.reconciliation.unresolved || ['mapViolations', 'counterpartGaps', 'findings'].some(key => has(report.reconciliation.unresolved[key]))) return 1;
  if (report.baseline?.status !== 'checked' || report.after?.status !== 'checked') return 1;
  if (has(report.after?.mapViolations) || has(report.after?.counterpartGaps) || has(report.unverifiedDesktop)) return 1;
  if (!has(report.areas)) return 1;
  for (const area of list(report.areas)) {
    if (!validResult(area.result) || !['updated', 'unchanged'].includes(area.status)) return 1;
    if (['incomplete', 'failed', 'aborted', 'pending'].includes(area.status) || area.result?.status === 'incomplete' || area.desktop?.status === 'unavailable') return 1;
    if (['suspectedDefects', 'unreachablePaths'].some(key => has(area.result?.[key]))) return 1;
    if (report.reconciliation?.status !== 'complete' && ['crossAreaFindings', 'requestedSharedFileChanges'].some(key => has(area.result?.[key]))) return 1;
    if (!area.manual && area.browserSuiteExcluded && area.desktop?.status !== 'ready') return 1;
    if (!area.manual && !area.browserSuiteExcluded && (area.status === 'updated' || has(area.result.filesChanged)) && !list(report.verification).some(item => item.areaId === area.id)) return 1;
    if (!area.manual && !area.browserSuiteExcluded && area.result?.suiteRun?.outcome && area.result.suiteRun.outcome !== 'passed') return 1;
  }
  if (list(report.verification).some(verificationHasGap)) return 1;
  return 0;
}

function verificationHasGap(item) {
  if (item.error || item.timedOut || item.sourceChanged || item.exitCode > 0 || !['passed', 'verified'].includes(item.status)) return true;
  if (item.outcome && !['passed', 'verified'].includes(item.outcome)) return true;
  if (has(item.problems) || list(item.cases).some(row => row.status !== 'verified')) return true;
  const counts = item.counts ?? {};
  if (Object.values(counts).some(count => !Number.isFinite(count) || count < 0)) return true;
  if (!(Number(counts.passed ?? counts.pass) > 0)) return true;
  return ['failed', 'fail', 'skipped', 'skip', 'flaky', 'unrun', 'unverified', 'incomplete'].some(key => Number(counts[key]) > 0);
}

const value = item => typeof item === 'string' ? item : JSON.stringify(item);
function rows(title, items) {
  return `\n### ${title}\n\n${has(items) ? items.map(item => `- ${value(item)}`).join('\n') : 'None.'}\n`;
}

/** Persist both machine-readable evidence and a complete human review artifact. */
export async function writeReport({ runDir, report }) {
  await mkdir(runDir, { recursive: true });
  const jsonPath = path.join(runDir, 'report.json');
  const markdownPath = path.join(runDir, 'report.md');
  let markdown = `# Feature sweep report\n\nScope: ${value(report.scope)}\n\nModel: ${report.model ?? 'default'}; concurrency: ${report.concurrency}; duration: ${report.durationMs ?? 0} ms; exit code: ${report.exitCode ?? determineExitCode(report)}.\n`;
  if (report.scope?.kind === 'filtered') markdown += '\nFiltered run did not run the full suite.\n';
  if (report.edition) markdown += `\nCompiled edition: ${report.edition}. Verification covers this edition only.\n`;
  markdown += rows('Skipped by edition', report.skippedByEdition);
  if (report.interrupted) markdown += `\nInterrupted${report.signal ? ` by ${report.signal}` : ''}.\n`;
  if (report.abortReason) markdown += `\nAborted: ${report.abortReason}\n`;
  markdown += '\n## Files changed\n';
  markdown += has(report.changedFiles) ? `\n${report.changedFiles.map(file => `- ${file.path} (${file.change ?? 'changed'}${file.preexisting ? '; pre-existing edits' : ''})${file.backupPath ? `; backup: [${file.backupPath}](${file.backupPath})` : ''}`).join('\n')}\n` : '\nNone.\n';
  markdown += '\n## Area outcomes\n';
  for (const area of list(report.areas)) {
    markdown += `\n### ${area.id}: ${area.status}\n\n${area.reason ?? ''}${area.manual ? ' Manual by design: code-and-map comparison; no live proof claimed.' : ''}\n`;
    if (area.artifacts) markdown += rows('Agent artifact links', area.artifacts.map(file => `[${file}](${file})`));
    if (area.desktop) markdown += `\nDesktop: ${value(area.desktop)}\n`;
    const result = area.result;
    if (!result) { markdown += '\nNo schema-valid result; work is incomplete.\n'; continue; }
    markdown += `\nSub-features changed: ${value(result.subFeatures)}\n\nCases changed: ${value(result.casesChanged)}\n\nLast agent suite run (not authoritative): ${value(result.suiteRun)}\n`;
    for (const [label, key] of [['Files and reasons', 'filesChanged'], ['Unreachable paths', 'unreachablePaths'], ['Suspected defects with evidence', 'suspectedDefects'], ['Cross-area findings', 'crossAreaFindings'], ['Requested shared-file changes', 'requestedSharedFileChanges']]) markdown += rows(label, result[key]);
  }
  markdown += '\n## Contract checks\n';
  for (const [phase, checks] of [['Before', report.baseline], ['After', report.after]]) {
    if (checks?.status !== 'checked') {
      markdown += `\n### ${phase}: map violations\n\nUnchecked (${checks?.status ?? 'not-run'}).\n\n### ${phase}: Counterpart gaps\n\nUnchecked (${checks?.status ?? 'not-run'}).\n`;
    } else {
      markdown += rows(`${phase}: map violations`, checks.mapViolations);
      markdown += rows(`${phase}: Counterpart gaps`, checks.counterpartGaps);
    }
  }
  markdown += '\n## Authoritative verification counts and artifacts\n';
  markdown += rows('Verification', report.verification);
  const fullSteps = report.fullVerification ? [report.fullVerification.suite, report.fullVerification.studioTest].filter(Boolean) : [];
  markdown += rows('Full verification', fullSteps);
  markdown += rows('Verification artifact links', [...list(report.verification), ...fullSteps].flatMap(item => list(item.artifacts)).map(file => `[${file}](${file})`));
  markdown += rows('New areas created', report.inventory?.newAreas ?? report.newAreas);
  markdown += rows('Orphan suites assigned', report.inventory?.orphanSuites);
  markdown += rows('Reconciliation', report.reconciliation ? [report.reconciliation] : []);
  markdown += rows('Unverified desktop areas', report.unverifiedDesktop);
  markdown += rows('Manual areas by design', report.manualAreas);
  markdown += rows('Fatal checkout guard results', report.guard?.fatal);
  markdown += rows('Checkout guard violations', report.guard?.violations);
  await writeFile(jsonPath, `${JSON.stringify(report, null, 2)}\n`);
  await writeFile(markdownPath, markdown);
  return { jsonPath, markdownPath };
}
