import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";

import { useFocusOnOpen } from "../../parts/Screen";
import { DesignFrame } from "./DesignFrame";

interface Design {
  readonly id: string;
  readonly label: string;
  readonly address: string;
  readonly version: string | null;
}

interface Standing extends Design {
  /** Grows with each look; the smallest leaves first. */
  readonly seen: number;
}

interface DesignShelfControl {
  /** Puts a design in view until the returned function is called. */
  show(design: Design): () => void;
  /** Whether its frame still stands here, so it can be shown without the Mac. */
  holds(id: string): boolean;
}

/** Each is a whole page with its scripts, so only the last few stay. */
const KEPT = 4;

const DesignShelfContext = createContext<DesignShelfControl | null>(null);

export function useDesignShelf(): DesignShelfControl {
  const shelf = useContext(DesignShelfContext);
  if (!shelf) throw new Error("DesignShelf is missing.");
  return shelf;
}

/**
 * Keeps the last designs open while the person looks elsewhere. Nobody can
 * read or set the scroll position of a frame without an origin, so the frame
 * itself has to stay: hidden, and as large as it was.
 */
export function DesignShelf({ children }: { children: ReactNode }) {
  const [standing, setStanding] = useState<readonly Standing[]>([]);
  const [shown, setShown] = useState<string | null>(null);
  const looks = useRef(0);
  const latest = useRef(standing);
  latest.current = standing;

  const show = useCallback((design: Design) => {
    looks.current += 1;
    const next: Standing = { ...design, seen: looks.current };
    setShown(design.id);
    setStanding((frames) => {
      const same = frames.some(({ id, version }) => id === design.id && version === design.version);
      // Moving a frame in the page would load it again, so each keeps its place.
      const updated = same
        ? frames.map((frame) => (frame.id === design.id ? next : frame))
        : [...frames.filter(({ id }) => id !== design.id), next];
      const oldest = updated.map(({ seen }) => seen).sort((left, right) => right - left)[KEPT - 1] ?? 0;
      return updated.filter(({ seen }) => seen >= oldest);
    });
    return () => setShown((current) => (current === design.id ? null : current));
  }, []);
  const holds = useCallback((id: string) => latest.current.some((frame) => frame.id === id), []);
  const control = useMemo(() => ({ show, holds }), [show, holds]);

  return (
    <DesignShelfContext.Provider value={control}>
      {children}
      {standing.length > 0 && <Frames standing={standing} shown={shown} />}
    </DesignShelfContext.Provider>
  );
}

function Frames({ standing, shown }: { standing: readonly Standing[]; shown: string | null }) {
  const shelf = useRef<HTMLDivElement>(null);
  const size = useSizeWhile(shelf, shown !== null);
  const current = standing.find(({ id }) => id === shown);
  return (
    <div
      ref={shelf}
      className={current ? "design-shelf" : "design-shelf away"}
      {...(current ? { role: "main", "aria-label": current.label, tabIndex: -1 } : { inert: "" })}
    >
      {current && <TakesFocus key={current.id} shelf={shelf} />}
      {standing.map(({ id, version, address, label }) => (
        <DesignFrame
          key={`${id} ${version}`}
          address={address}
          label={label}
          className={id === shown ? "" : "away"}
          style={current ? undefined : size.current}
        />
      ))}
    </div>
  );
}

/** Focus goes where any other screen puts it when it opens. */
function TakesFocus({ shelf }: { shelf: React.RefObject<HTMLDivElement> }) {
  useFocusOnOpen(shelf);
  return null;
}

function useSizeWhile(target: React.RefObject<HTMLElement>, watching: boolean) {
  const size = useRef<{ width: number; height: number }>();
  const note = useCallback(() => {
    const element = target.current;
    if (element?.clientHeight) size.current = { width: element.clientWidth, height: element.clientHeight };
  }, [target]);
  useLayoutEffect(() => {
    if (watching) note();
  }, [watching, note]);
  useEffect(() => {
    if (!watching || !target.current || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(note);
    observer.observe(target.current);
    return () => observer.disconnect();
  }, [watching, target, note]);
  return size;
}
