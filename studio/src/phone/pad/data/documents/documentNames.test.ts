import { expect, it } from "vitest";

import { attachmentOpens } from "./attachmentKind";
import { documentNames } from "./documentNames";

it("names a document by its file, and tells two alike apart", () => {
  expect(documentNames(["SPEC.md", "notes/design.html"])).toEqual(["SPEC", "design"]);
  expect(documentNames(["design.html", "design.md", "notes/cooks.md"])).toEqual(["design.html", "design.md", "cooks"]);
  expect(documentNames(["a/plan.md", "b/plan.md"])).toEqual(["a/plan.md", "b/plan.md"]);
});

it("opens images, text, Markdown and HTML, and only names the rest", () => {
  const opens = (name: string, mime = "", size = 10) => attachmentOpens(name, mime, size);
  expect(["a.PNG", "a.svg", "a.md", "a.html", "a.log", "README"].map((name) => opens(name)))
    .toEqual(["image", "image", "markdown", "html", "text", null]);
  expect(opens("README", "text/plain")).toBe("text");
  expect(opens("a.zip", "application/zip")).toBeNull();
  // More than the page could draw at once.
  expect(opens("a.log", "text/plain", 3_000_000)).toBeNull();
});
