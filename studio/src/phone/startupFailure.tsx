import { Component, type ReactNode } from "react";

/** The last screen left when nothing else can be drawn. */
export function StartupFailure({ error }: { readonly error: unknown }) {
  return (
    <div role="alert" className="flex h-full flex-col justify-center gap-3 bg-pane-bg p-6 font-sans text-md text-text-primary">
      <h1 className="text-lg font-semibold">Ticketry could not start</h1>
      <p className="break-words text-text-secondary">
        {error instanceof Error ? error.message : String(error)}
      </p>
      <button
        type="button"
        className="min-h-11 bg-focus-accent px-4 font-semibold text-pane-bg"
        onClick={() => window.location.reload()}
      >
        Try again
      </button>
    </div>
  );
}

interface BoundaryState {
  readonly failure: { readonly error: unknown } | null;
}

/** A phone has no console, so a crash must not leave an empty screen. */
export class StartupFailureBoundary extends Component<{ readonly children: ReactNode }, BoundaryState> {
  state: BoundaryState = { failure: null };

  static getDerivedStateFromError(error: unknown): BoundaryState {
    return { failure: { error } };
  }

  render(): ReactNode {
    const { failure } = this.state;
    return failure ? <StartupFailure error={failure.error} /> : this.props.children;
  }
}
