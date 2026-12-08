/**
 * Text whose live regions change only when its state does. `live` is a
 * prefix of `text` that a screen reader is told; the rest (bytes, files, a
 * percent) is drawn after it outside the regions, so ticking numbers are not
 * read out one by one. Both regions are always mounted, so a failure is read
 * from a region that was already on the page. With `alert`, the whole text
 * goes to the alert region instead.
 */
export function LiveStatusText({
  text,
  live = null,
  alert = false,
}: {
  text: string;
  live?: string | null;
  alert?: boolean;
}) {
  const spoken = live !== null && text.startsWith(live) ? live : text;
  return (
    <>
      <span role="status">{alert ? "" : spoken}</span>
      <span role="alert">{alert ? text : ""}</span>
      {alert ? null : text.slice(spoken.length)}
    </>
  );
}
