/** Proof over product integration ranges and Git parent evidence, in observed integration order. */
export function fastForwardCampaignViolations({ initialHead, finalHead, integrations }) {
  const violations = [];
  let previous = initialHead;
  let requested = "";
  if (!integrations.length) violations.push("No child integrated");
  for (const row of integrations) {
    const [base, tip, extra] = (row.integratedRange ?? "").split("..");
    if (!base || !tip || extra || base !== previous) violations.push(`${row.childId} does not extend the previous integration ${previous}`);
    if (!row.requestedAt || row.requestedAt < requested) violations.push(`${row.childId} integrated outside FIFO request order`);
    if (row.parents.length !== 1 || row.parents[0] !== base) violations.push(`${row.childId} is not a single parent fast-forward commit`);
    previous = tip;
    requested = row.requestedAt ?? "";
  }
  if (finalHead !== previous) violations.push(`Module HEAD ${finalHead} differs from the final integrated tip ${previous}`);
  return violations;
}
