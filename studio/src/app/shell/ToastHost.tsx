import { useToastStore, type ToastKind } from "./toastStore";
import { ToastActions } from "./ToastActions";
import {
  IconAlertTriangle,
  IconCheckCircle,
  IconInfo,
  IconX,
} from "../../shared/ui/icons";
import { useModalStore } from "../modal/modalStore";
import { useToastViewportPlacement } from "./useToastViewportPlacement";

/** Tint, icon colour and icon per kind: never colour alone. */
const TOAST_TONE: Record<ToastKind, { panel: string; icon: string }> = {
  error: {
    panel: "border-lifecycle-danger/40 from-lifecycle-danger/15 to-lifecycle-danger/15",
    icon: "text-lifecycle-danger",
  },
  warning: {
    panel: "border-lifecycle-attention/40 from-lifecycle-attention/15 to-lifecycle-attention/15",
    icon: "text-lifecycle-attention",
  },
  info: {
    panel: "border-lifecycle-active/40 from-lifecycle-active/15 to-lifecycle-active/15",
    icon: "text-lifecycle-active",
  },
  success: {
    panel: "border-lifecycle-success/40 from-lifecycle-success/15 to-lifecycle-success/15",
    icon: "text-lifecycle-success",
  },
};

// C3 (#638) toast surface (G16). Mounted once at the app root and stacked
// at the bottom-left, outside any presented native terminal. Success and
// informational toasts announce politely
// (role=status / aria-live=polite); errors assert (role=alert) so they're read
// even mid-action, and so do warnings (an outcome that went partly wrong).
export default function ToastHost() {
  const toasts = useToastStore((s) => s.toasts);
  const dismiss = useToastStore((s) => s.dismissToast);
  const settingsOpen = useModalStore((state) =>
    state.modalStack.some((modal) => modal.type === "settings"));
  const placement = useToastViewportPlacement(toasts.length > 0 && !settingsOpen);

  if (!toasts.length || settingsOpen) return null;

  return (
    <div
      ref={placement.ref}
      style={placement.style}
      className="pointer-events-none fixed z-[100] flex flex-col gap-2 overflow-y-auto"
      data-testid="toast-host"
      data-native-terminal-focus-preserving
    >
      {toasts.map((t) => {
        const assertive = t.kind === "error" || t.kind === "warning";
        const tone = TOAST_TONE[t.kind];
        return (
          <div
            key={t.id}
            role={assertive ? "alert" : "status"}
            aria-live={assertive ? "assertive" : "polite"}
            data-testid={`toast-${t.kind}`}
            onPointerDown={(event) => event.preventDefault()}
            // CODING-1546: opaque panel underneath; the lifecycle tint sits on
            // top as a flat gradient (background-image paints over
            // background-color), so the toast never shows through.
            className={`pointer-events-auto flex items-start gap-2.5 border bg-pane-panel bg-gradient-to-r px-3 py-2.5 shadow-lg ${tone.panel}`}
          >
            <span className={`mt-0.5 flex-none ${tone.icon}`}>
              {assertive
                ? <IconAlertTriangle size={16} />
                : t.kind === "info"
                  ? <IconInfo size={16} />
                  : <IconCheckCircle size={16} />}
            </span>
            <div className="flex-1">
              <span className="text-sm leading-snug text-text-primary">{t.message}</span>
              {t.actions ? (
                <ToastActions actions={t.actions} close={() => dismiss(t.id)} />
              ) : null}
            </div>
            <button
              type="button"
              aria-label="Dismiss"
              onClick={() => dismiss(t.id)}
              className="flex-none text-text-muted transition-colors hover:text-text-primary"
            >
              <IconX size={14} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
