/**
 * A chat-shaped placeholder drawn in the tab body whenever the native view is
 * not on screen. It pulses gently and stays still under reduced motion.
 */
export function ChatSkeleton() {
  return (
    <div
      aria-hidden="true"
      data-testid="agent-chat-skeleton"
      className="absolute inset-0 flex flex-col gap-4 overflow-hidden bg-pane-panel p-6 motion-safe:animate-pulse"
    >
      <div className="h-3 w-2/5 bg-pane-border" />
      <div className="ml-auto h-10 w-1/2 bg-pane-border" />
      <div className="h-16 w-3/4 bg-pane-border" />
      <div className="ml-auto h-8 w-1/3 bg-pane-border" />
      <div className="mt-auto h-12 w-full border border-pane-border" />
    </div>
  );
}
