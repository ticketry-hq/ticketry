import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';

// Destination bytes are moved into durable recovery storage before replacement.
// Exclusive links never overwrite a concurrent save. Once publication starts,
// cancellation waits for its commit boundary; I/O failures retain a manifest and
// every original/output file for recovery rather than pretending atomic success.
export async function publishAreaFiles({ repoDir, runDir, outputs, files, original, signal }, io = fs) {
  const recovery = path.join(runDir, 'publication');
  await io.mkdir(recovery, { recursive: true });
  const manifest = { status: 'prepared', files: [] };
  const persist = () => io.writeFile(path.join(recovery, 'manifest.json'), JSON.stringify(manifest, null, 2));
  for (const [index, file] of files.entries()) {
    signal?.throwIfAborted();
    if (file.change !== 'deleted') await io.copyFile(path.join(outputs, file.path), path.join(recovery, `output-${index}`));
  }
  await persist();
  signal?.throwIfAborted();
  try {
    // No cancellation checks inside this publication critical section.
    manifest.status = 'publishing';
    await persist();
    for (const [index, file] of files.entries()) {
      const destination = path.join(repoDir, file.path);
      const backup = path.join(recovery, String(index));
      const row = { path: file.path, change: file.change, backup, status: 'pending' };
      manifest.files.push(row);
      await persist();
      if (original[file.path]) {
        await io.rename(destination, backup);
        row.status = 'displaced';
        await persist();
        const stat = await io.lstat(backup);
        const actual = { hash: stat.isFile() ? createHash('sha256').update(await io.readFile(backup)).digest('hex') : null,
          kind: stat.isFile() ? 'file' : 'other', mode: stat.mode & 0o777 };
        if (JSON.stringify(actual) !== JSON.stringify(original[file.path])) {
          // Restore without replacing a newer destination; backup remains durable.
          try { await io.link(backup, destination); } catch (error) { if (error.code !== 'EEXIST') throw error; }
          throw new Error(`Source changed during publication: ${file.path}; retained at ${backup}`);
        }
      }
      if (file.change !== 'deleted') {
        await io.mkdir(path.dirname(destination), { recursive: true });
        await io.link(path.join(recovery, `output-${index}`), destination);
      }
      row.status = 'published';
      await persist();
    }
    manifest.status = 'committed';
    await persist();
  } catch (error) {
    manifest.status = 'interrupted';
    manifest.error = error.message;
    await persist();
    throw error;
  }
}
