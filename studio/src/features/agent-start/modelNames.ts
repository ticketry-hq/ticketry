const WORDS: Readonly<Record<string, string>> = { gpt: "GPT", xhigh: "Extra high" };

const capitalised = (word: string) =>
  WORDS[word.toLowerCase()] ?? word.charAt(0).toUpperCase() + word.slice(1);

/**
 * A model as people say it, for when no Mac has named it: `claude-opus-5-5`
 * is Opus 5.5, `gpt-6.3-astra` is GPT-6.3 Astra.
 */
export function modelDisplayName(slug: string): string {
  const named = slug
    .replace(/^claude-/, "")
    .replace(/-(\d+)-(\d+)$/, "-$1.$2")
    .split("-")
    .filter(Boolean)
    .map(capitalised)
    .join(" ");
  return named.replace(/^GPT /, "GPT-");
}

export function effortDisplayName(id: string): string {
  return capitalised(id);
}

const PROVIDERS: Readonly<Record<string, string>> = {
  claude: "Claude", codex: "Codex", agy: "Antigravity", gemini: "Gemini",
};

export function providerDisplayName(provider: string): string {
  return PROVIDERS[provider] ?? capitalised(provider);
}

/** An account in full: "Claude, Team account"; a provider's only one by its name. */
export function accountDisplayName(provider: string, name: string): string {
  const provided = providerDisplayName(provider);
  return name.toLowerCase() === provided.toLowerCase() ? provided : `${provided}, ${name} account`;
}
