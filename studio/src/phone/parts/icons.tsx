import type { ReactNode } from "react";

/** The phone's own line icons: 20-grid, heavier than Studio's so they read at arm's length. */
function Icon({ size = 20, children }: { size?: number; children: ReactNode }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 20 20"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.9"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export const BackIcon = () => <Icon size={22}><path d="M12.5 4L6.5 10l6 6" /></Icon>;
export const MoreIcon = () => (
  <Icon><path d="M4 10h.01M10 10h.01M16 10h.01" strokeWidth="3" strokeLinecap="round" /></Icon>
);
export const PlusIcon = () => <Icon size={24}><path d="M10 3v14M3 10h14" /></Icon>;
export const SearchIcon = () => (
  <Icon><circle cx="8.5" cy="8.5" r="5.5" /><path d="M13 13l5 5" /></Icon>
);
export const IdeaIcon = () => <Icon><path d="M4 16l1-4L14 3l3 3-9 9z" /></Icon>;
export const ConversationIcon = () => <Icon><path d="M3 4h14v10H9l-4 3v-3H3z" /></Icon>;
export const SendIcon = () => <Icon><path d="M10 17V4M4.5 9.5L10 4l5.5 5.5" /></Icon>;
export const StopIcon = () => (
  <Icon><rect x="5" y="5" width="10" height="10" fill="currentColor" /></Icon>
);
export const CloseIcon = () => <Icon size={18}><path d="M5 5l10 10M15 5L5 15" /></Icon>;
export const CheckIcon = () => <Icon size={18}><path d="M4 10.5l4 4 8-9" /></Icon>;
export const DownIcon = () => <Icon size={16}><path d="M10 4v12M4.5 10.5L10 16l5.5-5.5" /></Icon>;
export const MenuIcon = () => <Icon><path d="M3 5h14M3 10h14M3 15h14" /></Icon>;
export const GearIcon = () => (
  <Icon size={18}>
    <circle cx="10" cy="10" r="2.5" />
    <path d="M8.8 2.5h2.4l.4 2 1.6.7 1.7-1.1 1.7 1.7-1.1 1.7.7 1.6 2 .4v2.4l-2 .4-.7 1.6 1.1 1.7-1.7 1.7-1.7-1.1-1.6.7-.4 2H8.8l-.4-2-1.6-.7-1.7 1.1-1.7-1.7 1.1-1.7-.7-1.6-2-.4V8.9l2-.4.7-1.6-1.1-1.7 1.7-1.7 1.7 1.1 1.6-.7z" />
  </Icon>
);
/** Points right when closed, down when open. */
export const FoldIcon = () => <Icon size={14}><path d="M7 4l6 6-6 6" /></Icon>;
