import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";

import { CloseIcon } from "./icons";
import type { ToastAction } from "./phoneShellContext";

const VISIBLE_MS = 4_000;

interface ToastMessage {
  readonly text: string;
  readonly action: ToastAction | null;
  readonly problem: boolean;
}

interface ToastControls {
  readonly toast: ToastMessage | null;
  say(text: string, action?: ToastAction): void;
  sayProblem(text: string, retry?: () => void): void;
  dismiss(): void;
}

const ToastContext = createContext<ToastControls | null>(null);

export function useToast(): ToastControls {
  const controls = useContext(ToastContext);
  if (!controls) throw new Error("ToastProvider is missing.");
  return controls;
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toast, setToast] = useState<ToastMessage | null>(null);

  useEffect(() => {
    if (!toast || toast.problem) return;
    const timer = setTimeout(() => setToast(null), VISIBLE_MS);
    return () => clearTimeout(timer);
  }, [toast]);

  const say = useCallback(
    (text: string, action?: ToastAction) => setToast({ text, action: action ?? null, problem: false }),
    [],
  );
  const sayProblem = useCallback(
    (text: string, retry?: () => void) =>
      setToast({ text, action: retry ? { label: "Retry", run: retry } : null, problem: true }),
    [],
  );
  const dismiss = useCallback(() => setToast(null), []);
  const controls = useMemo(
    () => ({ toast, say, sayProblem, dismiss }),
    [toast, say, sayProblem, dismiss],
  );
  return <ToastContext.Provider value={controls}>{children}</ToastContext.Provider>;
}

/**
 * Where the current screen shows its message: beside the + button on home,
 * under the header on an agent, above the dock elsewhere,
 * or inside a sheet that stays open while things happen. The region is always
 * there so a screen reader hears what is put into it.
 */
export function ToastPlace({ at }: { at: "home" | "top" | "dock" | "sheet" }) {
  const { toast, dismiss } = useToast();
  return (
    <div className={`toast-place at-${at}`} role="status">
      {toast && (
        <div className={toast.problem ? "toast problem" : "toast"}>
          <span>{toast.text}</span>
          {toast.action && (
            <button
              type="button"
              onClick={() => {
                dismiss();
                toast.action?.run();
              }}
            >
              {toast.action.label}
            </button>
          )}
          {toast.problem && (
            <button type="button" className="icon" aria-label="Dismiss" onClick={dismiss}>
              <CloseIcon />
            </button>
          )}
        </div>
      )}
    </div>
  );
}
