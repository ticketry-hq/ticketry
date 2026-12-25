import type { PhoneBoard } from "../data/phoneData";

/**
 * The module a draft goes to, or null when the person must choose one: words
 * written for a module that was removed since never move to another by themselves.
 */
export function draftModule(
  board: PhoneBoard,
  { words, moduleId, inView }: { words: string; moduleId: string | null; inView: string | null },
): string | null {
  if (moduleId && board.moduleById.has(moduleId)) return moduleId;
  if (moduleId && words.trim()) return null;
  if (inView && board.moduleById.has(inView)) return inView;
  return (board.modules[0] ?? board.allModules[0])?.id ?? null;
}
