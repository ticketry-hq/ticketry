import { documentLabel } from "../../../../features/documents/documentLabel";

/**
 * A tab's name for each file: its own without the extension, as on the Mac.
 * Two that would read the same are told apart by extension, else by folder.
 */
export function documentNames(paths: readonly string[]): string[] {
  const fileName = (path: string) => path.split("/").at(-1)!;
  const isAlone = (name: (path: string) => string, path: string) =>
    paths.filter((other) => name(other).toLowerCase() === name(path).toLowerCase()).length === 1;
  return paths.map((path) => {
    if (isAlone(documentLabel, path)) return documentLabel(path);
    return isAlone(fileName, path) ? fileName(path) : path;
  });
}
