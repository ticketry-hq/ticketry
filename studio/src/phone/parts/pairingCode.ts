const LENGTH = 8;

const letters = (text: string) => text.toUpperCase().replace(/[^A-Z0-9]/g, "");

/** What was typed or pasted, as the Mac shows it: `ABCD-2345`. */
export function formatPairingCode(text: string): string {
  const code = letters(text).slice(0, LENGTH);
  return code.length > LENGTH / 2 ? `${code.slice(0, 4)}-${code.slice(4)}` : code;
}

export const isWholePairingCode = (text: string) => letters(text).length === LENGTH;
