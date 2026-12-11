export function formatWorkItemDisplayIdentifier(
  sequenceId: string | number | null | undefined,
): string {
  return decimal(sequenceId) === null ? "" : `T-${sequenceId}`;
}

/** Compare decimal ticket numbers without passing them through a JS number. */
export function compareTicketNumbers(left: string | number, right: string | number): number {
  const a = decimal(left) ?? 0n;
  const b = decimal(right) ?? 0n;
  return a < b ? -1 : a > b ? 1 : 0;
}

function decimal(value: string | number | null | undefined): bigint | null {
  if (typeof value === "number") {
    return Number.isSafeInteger(value) && value >= 0 ? BigInt(value) : null;
  }
  return typeof value === "string" && /^\d+$/.test(value) ? BigInt(value) : null;
}
