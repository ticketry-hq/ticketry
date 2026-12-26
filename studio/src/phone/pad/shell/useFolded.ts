import { usePadShell } from "./padShellContext";

/** Whether one part of a module's list is folded, kept on this iPad for that module. */
export function useFolded(moduleId: string, part: string, initial: boolean): [boolean, (folded: boolean) => void] {
  const { record, recordStore } = usePadShell();
  return [
    record.folded[moduleId]?.[part] ?? initial,
    (folded) => recordStore.update((current) => ({
      folded: { ...current.folded, [moduleId]: { ...current.folded[moduleId], [part]: folded } },
    })),
  ];
}
