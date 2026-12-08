import { createApolloStore } from "../../shared/apollo/localState";

export type ToastKind = "success" | "info" | "warning" | "error";

/**
 * A way forward offered in a toast. Pressing it closes the toast and runs it.
 * An action that cannot be undone asks first: its button turns into
 * `confirm.label` beside "Keep".
 */
export interface ToastAction {
  readonly label: string;
  readonly run: () => void;
  readonly confirm?: { readonly label: string };
}

export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
  actions?: readonly ToastAction[];
}

interface ToastState {
  toasts: Toast[];
  pushToast: (kind: ToastKind, message: string, actions?: readonly ToastAction[]) => number;
  dismissToast: (id: number) => void;
}

const SUCCESS_TTL_MS = 4_000;
const ERROR_TTL_MS = 8_000;
let toastSequence = 0;

export const useToastStore = createApolloStore<ToastState>("shell-toasts", (set, get) => ({
  toasts: [],
  pushToast(kind, message, actions) {
    const id = ++toastSequence;
    const offered = actions?.length ? actions : undefined;
    set((state) => ({
      toasts: [...state.toasts, offered ? { id, kind, message, actions: offered } : { id, kind, message }],
    }));
    // A toast with a way forward stays until it is used or dismissed: an
    // action that vanishes while it is read cannot be taken.
    if (!offered) {
      setTimeout(
        () => get().dismissToast(id),
        kind === "error" || kind === "warning" ? ERROR_TTL_MS : SUCCESS_TTL_MS,
      );
    }
    return id;
  },
  dismissToast(id) {
    set((state) => ({ toasts: state.toasts.filter((toast) => toast.id !== id) }));
  },
}));

export const toast = {
  success: (message: string) => useToastStore.getState().pushToast("success", message),
  info: (message: string) => useToastStore.getState().pushToast("info", message),
  warning: (message: string, actions?: readonly ToastAction[]) =>
    useToastStore.getState().pushToast("warning", message, actions),
  error: (message: string, actions?: readonly ToastAction[]) =>
    useToastStore.getState().pushToast("error", message, actions),
};
