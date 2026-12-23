import type { ReactNode } from "react";

function Glyph({ size = 15, width = 1.4, children }: { size?: number; width?: number; children: ReactNode }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth={width}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className="flex-none"
    >
      {children}
    </svg>
  );
}

const PROVIDER_MARKS: Readonly<Record<string, { className: string; mark: ReactNode }>> = {
  claude: {
    className: "text-provider-claude",
    mark: <Glyph width={1.8}><path d="M8 1.5v13M1.5 8h13M3.4 3.4l9.2 9.2M12.6 3.4l-9.2 9.2" /></Glyph>,
  },
  codex: {
    className: "text-provider-codex",
    mark: <Glyph width={1.5}><path d="M8 1.5l5.6 3.2v6.6L8 14.5l-5.6-3.2V4.7z" /><path d="M5.8 6l2 2-2 2M8.6 10h2" /></Glyph>,
  },
  gemini: {
    className: "text-provider-gemini",
    mark: <Glyph width={1.5}><path d="M8 1.5c.6 4 2.500 5.900 6.500 6.500-4 .6-5.900 2.500-6.500 6.500-.6-4-2.500-5.900-6.500-6.500 4-.6 5.900-2.500 6.500-6.500z" /></Glyph>,
  },
  agy: {
    className: "text-provider-agy",
    mark: <Glyph width={1.9}><path d="M2 13.500C5 13 5.500 2.500 8 2.500S11 13 14 13.500" /></Glyph>,
  },
};

/** Which provider a model or account belongs to, in its own colour. */
export function ProviderMark({ provider }: { provider: string }) {
  const known = PROVIDER_MARKS[provider];
  return known ? <span className={known.className}>{known.mark}</span> : null;
}

const STAR = "M8 1.300l2 4.300 4.700.6-3.500 3.200.9 4.700L8 11.800l-4.100 2.300.9-4.700L1.300 6.200 6 5.600z";

export function StarIcon({ filled }: { filled: boolean }) {
  return (
    <svg width={14} height={14} viewBox="0 0 16 16" aria-hidden="true" className="flex-none"
      fill={filled ? "currentColor" : "none"} stroke="currentColor" strokeWidth={1.3} strokeLinejoin="round">
      <path d={STAR} />
    </svg>
  );
}

export const EffortIcon = () => (
  <Glyph size={14} width={1.5}><path d="M3 13a6.500 6.500 0 1 1 10 0M8 9.500l3-3.500" /></Glyph>
);

export function MacIcon({ name }: { name: string }) {
  return /\b(mini|studio)\b/i.test(name)
    ? <Glyph><rect x="1.5" y="5" width="13" height="6.5" rx="1.500" /><path d="M11.500 8.300h.01" /></Glyph>
    : <Glyph><path d="M3 3h10v7.500H3zM1 13h14" /></Glyph>;
}

export const ChatIcon = () => (
  <Glyph size={14}><path d="M2 3h12v8H7l-3 2.500V11H2z" /></Glyph>
);

export const TerminalIcon = () => (
  <Glyph size={14}><path d="M1.500 2.500h13v11h-13zM4 6l2 2-2 2M8 10h3" /></Glyph>
);
