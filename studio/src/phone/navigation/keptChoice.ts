import { useCallback, useState } from "react";

import { useRemembered } from "./screenMemory";

const storageKey = (name: string) => `ticketry-phone.${name}:v1`;

function read(name: string): boolean | null {
  try {
    const saved = localStorage.getItem(storageKey(name));
    return saved === null ? null : saved === "true";
  } catch {
    return null;
  }
}

/** A yes or no about how the lists look, kept on this phone after the app closes. */
export function useKeptChoice(name: string, initial: boolean): [boolean, (value: boolean) => void] {
  const [saved] = useState(() => read(name));
  const [value, setValue] = useRemembered(`kept:${name}`, saved ?? initial);
  const keep = useCallback((next: boolean) => {
    setValue(next);
    try {
      localStorage.setItem(storageKey(name), String(next));
    } catch {
      // It then lasts as long as the page.
    }
  }, [name, setValue]);
  return [value, keep];
}
