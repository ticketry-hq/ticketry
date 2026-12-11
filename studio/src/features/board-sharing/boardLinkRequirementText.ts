import type { BoardLinkRequirement } from "../../runtime/boardSharing";

/** Each fix names the Mac where the person makes it; without a Mac name it is this Mac. */
export function boardLinkRequirementText(item: BoardLinkRequirement, macName?: string) {
  const other = macName ?? "the other Mac";
  switch (item) {
    case "my-t3-code": return "Switch this Mac to My T3 Code mode in T3 Code.";
    case "linked-environments": return "Turn on Linked environments in T3 Code.";
    case "outbound-full-access": return `Give this Mac a full-access link to ${other} in T3 Code.`;
    case "inbound-full-access": return `On ${other}, give T3 Code a full-access link back to this Mac.`;
    case "preview-tunnel": return macName
      ? `On ${macName}, enable the preview tunnel in T3 Code.`
      : "Enable the preview tunnel in T3 Code on this Mac.";
    case "pairing-permissions": return "Connect again in T3 Code with a new pairing link that grants the required permissions.";
  }
}
