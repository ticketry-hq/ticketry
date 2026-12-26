/** How many agents wait for the person there. Nothing when none does. */
export function WaitingCount({ count }: { count: number }) {
  if (!count) return null;
  return (
    <span className="count" aria-label={`${count} waiting for you`}>
      {count}
    </span>
  );
}
