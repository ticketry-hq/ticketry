/** Tells an open screen that the one thing it shows may have changed. */
export interface ChangeSignal {
  emit(id: string): void;
  emitAll(): void;
  /** Returns the way to stop listening. */
  on(id: string, listener: () => void): () => void;
}

export function createChangeSignal(): ChangeSignal {
  const listeners = new Map<string, Set<() => void>>();
  return {
    emit(id) {
      for (const listener of [...listeners.get(id) ?? []]) listener();
    },
    emitAll() {
      for (const listener of [...listeners.values()].flatMap((set) => [...set])) listener();
    },
    on(id, listener) {
      const set = listeners.get(id) ?? new Set();
      listeners.set(id, set.add(listener));
      return () => {
        set.delete(listener);
        if (set.size === 0 && listeners.get(id) === set) listeners.delete(id);
      };
    },
  };
}
