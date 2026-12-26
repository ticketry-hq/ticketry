/** Invented changes to a made-up recipe app. */
import type { ChangedFile, FileDiff } from "../../data/changes/changesData";

const patch = (path: string, body: string) =>
  `diff --git a/${path} b/${path}\nindex 3f2a1bc..9d0e4f7 100644\n--- a/${path}\n+++ b/${path}\n${body}\n`;

const PATCHES: Record<string, string> = {
  "src/cookbooks/CookbookPicker.tsx": `@@ -12,9 +12,16 @@ export function CookbookPicker({ onPick }: Props) {
   const cookbooks = useCookbooks();
-  const names = cookbooks.map((one) => one.name);
+  const [search, setSearch] = useState("");
+  const found = useMemo(
+    () => searchCookbooks(cookbooks, search),
+    [cookbooks, search],
+  );
   return (
     <Menu label="Cookbooks">
-      <MenuItem onSelect={createCookbook}>New cookbook</MenuItem>
+      <MenuItem first onSelect={createCookbook}>New cookbook</MenuItem>
+      <SearchField value={search} onChange={setSearch} />
+      {found.map((one) => (
+        <MenuItem key={one.id} onSelect={() => onPick(one)}>{one.name}</MenuItem>
+      ))}
     </Menu>
   );
 }`,
  "src/cookbooks/searchCookbooks.ts": `@@ -0,0 +1,8 @@
+import type { Cookbook } from "./cookbook";
+
+/** Those whose name has every word typed, the last opened first. */
+export function searchCookbooks(all: readonly Cookbook[], typed: string) {
+  const words = typed.toLowerCase().split(" ").filter(Boolean);
+  return all.filter(({ name }) =>
+    words.every((word) => name.toLowerCase().includes(word)));
+}`,
  "docs/cookbooks.md": `@@ -4,5 +4,4 @@

 Open a cookbook from the **+** button.

-The button only creates new ones. To see an old one, restart the app.
-Closed cookbooks are kept for a year.
+It also finds the ones you closed. They are kept for a year.`,
};

export const DEMO_FILES: readonly ChangedFile[] = [
  { path: "src/cookbooks/CookbookPicker.tsx", previousPath: null, status: "modified", insertions: 9, deletions: 2 },
  { path: "src/cookbooks/searchCookbooks.ts", previousPath: null, status: "added", insertions: 8, deletions: 0 },
  { path: "docs/cookbooks.md", previousPath: null, status: "modified", insertions: 1, deletions: 2 },
];

/** What a diff view cannot show. */
export const DEMO_ODD_FILES: readonly ChangedFile[] = [
  { path: "assets/cookbook-cover.png", previousPath: null, status: "added", insertions: null, deletions: null },
  { path: "data/recipes.json", previousPath: null, status: "modified", insertions: 5210, deletions: 4988 },
  { path: "src/shared/Search_field_with_a_name_that_is_far_too_long_for_one_line.tsx", previousPath: "src/shared/Search.tsx", status: "renamed", insertions: 0, deletions: 0 },
];

export function demoDiff(path: string): FileDiff {
  if (path.endsWith(".png")) {
    return { path, binary: true, truncated: false, patch: `diff --git a/${path} b/${path}\nnew file mode 100644\nBinary files /dev/null and b/${path} differ\n` };
  }
  if (path === "data/recipes.json") {
    return { path, binary: false, truncated: true, patch: patch(path, `@@ -1,4 +1,4 @@\n {\n-  "version": 3,\n+  "version": 4,\n   "recipes": [`) };
  }
  const body = PATCHES[path];
  return { path, binary: false, truncated: false, patch: body ? patch(path, body) : `diff --git a/src/shared/Search.tsx b/${path}\nsimilarity index 100%\nrename from src/shared/Search.tsx\nrename to ${path}\n` };
}
