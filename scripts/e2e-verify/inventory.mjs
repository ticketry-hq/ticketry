import { readFile } from 'node:fs/promises';
import { resolve, relative } from 'node:path';
import { pathToFileURL } from 'node:url';
import { validateWriteSets } from './checkout-paths.mjs';

/** I3 remains authoritative; this adapter fills only I1 prose fields it omits. */
export async function loadInventory(repoDir) {
  const modulePath = resolve(repoDir, 'studio/src/test/feature-map/featureSuites.mjs');
  const { deriveFeatureRegistry } = await import(pathToFileURL(modulePath).href);
  const { markdownLinks, linkPath } = await import(pathToFileURL(resolve(repoDir, 'studio/src/test/feature-map/markdown.mjs')).href);
  const registry = deriveFeatureRegistry(resolve(repoDir, 'docs/feature-map'), resolve(repoDir, 'studio/e2e'), repoDir);
  return Promise.all(registry.features.map(async feature => {
    if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(feature.id)) throw new Error(`Invalid area id: ${feature.id}`);
    validateWriteSets([feature.path]);
    const source = await readFile(resolve(repoDir, feature.path), 'utf8');
    const surfaces = source.match(/^Surfaces:[ \t]*([^\n]+)$/m)?.[1].split(',').map(value => value.trim()) ?? [];
    if (!surfaces.length || surfaces.some(surface => !['browser', 'desktop', 'manual'].includes(surface))) throw new Error(`Invalid or missing Surfaces: ${feature.path}`);
    const relevantSection = source.match(/^## Relevant code[ \t]*\r?\n([\s\S]*?)(?=^## |$(?![\s\S]))/m)?.[1] ?? '';
    const inlinePaths = [...relevantSection.matchAll(/`([^`]+)`/g)]
      .map(match => match[1].replace(/:\d+(?:-\d+)?$/, '').replace(/\/$/, ''))
      .filter(value => !/\s/.test(value) && (value.includes('/') || /^[^/]+\.[a-z0-9]+$/i.test(value)));
    const linkedPaths = markdownLinks(relevantSection, source).map(linkPath).filter(Boolean)
      .map(value => relative(repoDir, resolve(repoDir, 'docs/feature-map', value)).replaceAll('\\', '/'));
    const relevantCode = [...new Set([...inlinePaths, ...linkedPaths])];
    if (!relevantCode.length) throw new Error(`Missing Relevant code paths: ${feature.path}`);
    const suitePaths = feature.suitePath ? [feature.suitePath] : [];
    validateWriteSets([...suitePaths, ...relevantCode]);
    return {
      ...feature, entryPath: feature.path, suitePaths, surfaces, relevantCode,
      selection: { specFiles: suitePaths, tags: suitePaths.length ? [`@feature-${feature.id}`] : [] },
      exclusion: feature.suite?.exclusion ?? null,
      manual: surfaces.every(surface => surface === 'manual') || feature.suite?.exclusion === 'manual',
    };
  }));
}

export function selectAreas(inventory, features) {
  return [...new Set(features)].map(id => {
    const area = inventory.find(item => item.id === id);
    if (!area) throw new Error(`Unknown area id: ${id}`);
    return area;
  });
}

/** Consume I3's edition metadata; a full sweep describes one compiled edition. */
export function selectSweepInventory(inventory, { edition, features = [] }) {
  const selected = features.length ? selectAreas(inventory, features) : inventory;
  const areas = [], skipped = [];
  for (const area of selected) {
    if (area.editions?.length && !area.editions.includes(edition)) {
      if (features.length) throw new Error(`Area ${area.id} is not in ${edition}; rerun with TICKETRY_EDITION=${area.editions.join(' or ')}.`);
      skipped.push({ id: area.id, editions: area.editions, reason: `Not available in ${edition}` });
    } else {
      areas.push(area);
    }
  }
  return { areas, skipped };
}

/** Full sweeps alone turn delivered I2 coverage findings into area assignments. */
export async function expandFullInventory(repoDir, inventory, checks) {
  const areas = inventory.map(area => ({ ...area, suitePaths: [...area.suitePaths], selection: { ...area.selection, specFiles: [...area.selection.specFiles], tags: [...area.selection.tags] } }));
  const newAreas = [];
  for (const finding of checks.mapViolations ?? []) {
    if (finding.code !== 'coverage') continue;
    validateWriteSets([finding.path]);
    const folder = finding.path.replace(/\/$/, '').split('/').at(-1);
    const id = folder.replace(/([A-Z]+)([A-Z][a-z])/g, '$1-$2').replace(/([a-z0-9])([A-Z])/g, '$1-$2').replace(/[^a-zA-Z0-9]+/g, '-').replace(/^-|-$/g, '').toLowerCase();
    if (!id) throw new Error(`Invalid new area folder: ${finding.path}`);
    const existing = areas.find(area => area.id === id);
    if (existing) {
      if (existing.unmappedFolder === finding.path) continue;
      throw new Error(`Conflicting new area id: ${id} for ${finding.path}; existing area owns ${existing.entryPath}`);
    }
    const suitePath = `studio/e2e/features/${id}.spec.ts`;
    areas.push({ id, path: `docs/feature-map/${id}.md`, entryPath: `docs/feature-map/${id}.md`, suitePath, suitePaths: [suitePath], surfaces: ['browser', 'desktop'], relevantCode: [finding.path], selection: { specFiles: [suitePath], tags: [`@feature-${id}`] }, exclusion: null, manual: false, new: true, unmappedFolder: finding.path });
    newAreas.push(id);
  }
  const orphanFindings = (checks.counterpartGaps ?? []).filter(finding => finding.rule === 2 && /\borphan suite\b/.test(finding.message));
  const orphanSuites = [];
  if (orphanFindings.length) {
    const { deriveFeatureRegistry } = await import(pathToFileURL(resolve(repoDir, 'studio/src/test/feature-map/featureSuites.mjs')).href);
    const registry = deriveFeatureRegistry(resolve(repoDir, 'docs/feature-map'), resolve(repoDir, 'studio/e2e'), repoDir);
    for (const finding of orphanFindings) {
      validateWriteSets([finding.path]);
      if (orphanSuites.some(item => item.path === finding.path)) continue;
      const suite = registry.suites.find(item => item.path === finding.path);
      const ids = [...new Set((suite?.declarations ?? []).map(item => item.id).filter(Boolean))];
      const area = ids.length === 1 ? areas.find(item => item.id === ids[0]) : undefined;
      orphanSuites.push({ path: finding.path, areaId: area?.id ?? null });
      if (area) {
        area.suitePaths = [...new Set([...area.suitePaths, finding.path])];
        area.selection.specFiles = [...area.suitePaths];
        area.selection.tags = [`@feature-${area.id}`];
      }
    }
  }
  return { areas, newAreas, orphanSuites };
}
