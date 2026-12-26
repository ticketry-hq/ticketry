import { describe, expect, it } from "vitest";

import { safeMarkdown } from "./markdown";

describe("markdown from a ticket or an agent", () => {
  it("shows a link as its words and an image as its caption", () => {
    const html = safeMarkdown(
      "See [**the plan**](https://example.com) and ![a screen](https://example.com/a.png). <a href='https://example.com'>raw</a> <img src='https://example.com/b.png'>",
    );
    expect(html).toContain("See <strong>the plan</strong> and [a screen]. raw");
    expect(html).not.toMatch(/href|src|<a|<img/);
  });

  it("drops scripts, handlers and class names", () => {
    const html = safeMarkdown(
      '<script>alert(1)</script><p onclick="alert(1)" class="sheet" style="position:fixed">text</p>',
    );
    expect(html).toBe("<p>text</p>");
  });

  it("keeps tables and code as they are written", () => {
    expect(safeMarkdown("| a | b |\n| - | - |\n| 1 | `<x>` |")).toContain("<td><code>&lt;x&gt;</code></td>");
    expect(safeMarkdown("```html\n<b>\n```")).toContain("<code>&lt;b&gt;\n</code>");
  });
});
