import { validateWriteSets } from './checkout-paths.mjs';

export function computeWriteSets(areas, runDir) {
  validateWriteSets([runDir]);
  const planned = areas.map(area => {
    if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(area.id)) throw new Error(`Invalid area id: ${area.id}`);
    const scratchDir = `${runDir}/areas/${area.id}/scratch`;
    const writeSet = [...new Set([area.entryPath, ...area.suitePaths, `${scratchDir}/`])];
    validateWriteSets(writeSet);
    return { ...area, scratchDir, writeSet };
  });
  for (let left = 0; left < planned.length; left += 1) {
    for (let right = left + 1; right < planned.length; right += 1) {
      for (const a of planned[left].writeSet) for (const b of planned[right].writeSet) {
        const leftPath = a.replace(/\/$/, ''), rightPath = b.replace(/\/$/, '');
        if (leftPath === rightPath || leftPath.startsWith(`${rightPath}/`) || rightPath.startsWith(`${leftPath}/`)) throw new Error(`Overlapping write sets for ${planned[left].id} and ${planned[right].id}: ${a}, ${b}`);
      }
    }
  }
  return planned;
}
