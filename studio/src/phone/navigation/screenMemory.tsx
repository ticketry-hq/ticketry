import {
  createContext,
  useCallback,
  useContext,
  useLayoutEffect,
  useState,
  useSyncExternalStore,
  type ReactNode,
  type RefObject,
} from "react";

/**
 * What a screen was like when the person left it: scroll position, open
 * groups, a search, a half-answered question. Screens unmount when they are
 * left, so this lives above them, for as long as the page does.
 */
interface ScreenMemory {
  get(key: string): unknown;
  set(key: string, value: unknown): void;
  /** Stores without telling anyone: nothing draws from a scroll position. */
  note(key: string, value: unknown): void;
  subscribe(listener: () => void): () => void;
}

function createScreenMemory(): ScreenMemory {
  const values = new Map<string, unknown>();
  const listeners = new Set<() => void>();
  return {
    get: (key) => values.get(key),
    set: (key, value) => {
      values.set(key, value);
      listeners.forEach((listener) => listener());
    },
    note: (key, value) => void values.set(key, value),
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

const ScreenMemoryContext = createContext<ScreenMemory | null>(null);

export function ScreenMemoryProvider({ children }: { children: ReactNode }) {
  const [memory] = useState(createScreenMemory);
  return <ScreenMemoryContext.Provider value={memory}>{children}</ScreenMemoryContext.Provider>;
}

function useScreenMemory(): ScreenMemory {
  const memory = useContext(ScreenMemoryContext);
  if (!memory) throw new Error("ScreenMemoryProvider is missing.");
  return memory;
}

/** `useState` that outlives the screen. `initial` must be stable or primitive. */
export function useRemembered<T>(key: string, initial: T): [T, (value: T) => void] {
  const memory = useScreenMemory();
  const value = useSyncExternalStore(
    memory.subscribe,
    () => (memory.get(key) as T | undefined) ?? initial,
  );
  const set = useCallback((next: T) => memory.set(key, next), [memory, key]);
  return [value, set];
}

/** What other screens remember, for a key that is only known later. */
export function useMemoryOfScreens(): Pick<ScreenMemory, "get" | "set"> {
  return useScreenMemory();
}

/** Forgets one remembered value, such as the last search's scroll position. */
export function useForget(): (key: string) => void {
  const memory = useScreenMemory();
  return useCallback((key) => memory.set(key, undefined), [memory]);
}

export const scrollKey = (place: string) => `scroll:${place}`;

/** Puts a scroller back where it was. `ready` is false until its content is drawn. */
export function useRememberedScroll(
  scroller: RefObject<HTMLElement>,
  place: string,
  ready = true,
): () => void {
  const memory = useScreenMemory();
  const key = scrollKey(place);
  useLayoutEffect(() => {
    if (ready && scroller.current) scroller.current.scrollTop = (memory.get(key) as number) ?? 0;
  }, [memory, key, ready, scroller]);
  return useCallback(() => {
    if (ready && scroller.current) memory.note(key, scroller.current.scrollTop);
  }, [memory, key, ready, scroller]);
}
