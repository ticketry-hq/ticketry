import { render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { drawDiffsInTests } from "../../../../phone/pad/demo/changes/drawDiffsInTests";
import PatchViewer from "./PatchViewer";

beforeEach(drawDiffsInTests);
afterEach(() => vi.unstubAllGlobals());

const patch = (line: string) =>
  `diff --git a/soup.md b/soup.md\nnew file mode 100644\nindex 0000000..7c77088\n--- /dev/null\n+++ b/soup.md\n@@ -0,0 +1 @@\n+${line}\n`;

it("draws a new patch that has as many lines as the one before", async () => {
  const { container, rerender } = render(<PatchViewer patch={patch("Leek soup")} />);
  const drawn = () => container.querySelector("diffs-container")?.shadowRoot?.textContent;
  await waitFor(() => expect(drawn()).toContain("Leek soup"));
  rerender(<PatchViewer patch={patch("Onion soup")} />);
  await waitFor(() => expect(drawn()).toContain("Onion soup"));
  expect(drawn()).not.toContain("Leek soup");
});
