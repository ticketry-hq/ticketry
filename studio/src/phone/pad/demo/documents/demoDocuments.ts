/** Invented files for the ticket “Decide how servings are rounded”. */
import type { FileText, PadAttachment, PadDocument } from "../../data/documents/documentsData";

export interface DemoFile<T> {
  readonly shown: T;
  readonly text: string;
}

const SPEC = `# How servings are rounded

A recipe for four, cooked for three, asks for **1.5 eggs**. This decides what the page says then.

## What people see

| Ingredient | Exact | Shown |
| --- | --- | --- |
| Eggs | 1.5 | 1 to 2 |
| Flour | 187.5 g | 190 g |
| Salt | 0.75 tsp | ¾ tsp |

## Rules

1. Things you can only have whole become a range.
2. Weights round to the nearest 5 g, and to 10 g above 100 g.
3. Spoons use quarters.

- [x] Ask Mara about eggs
- [ ] Decide what a pinch becomes

${Array.from({ length: 14 }, (_, at) => `### Case ${at + 1}

Someone cooks for ${at + 1}. The list shows what they need to buy, and the steps show what they need to add. Both must name the same amount, or the last step looks wrong.
`).join("\n")}`;

const DESIGN = `<!doctype html><meta charset="utf-8"><title>Rounding</title>
<style>body{margin:0;font:16px system-ui;color:#222;background:#faf7f2}header{padding:28px 32px;background:#264653;color:#fff}
main{padding:24px 32px;max-width:640px}li{display:flex;justify-content:space-between;padding:14px 0;border-bottom:1px solid #ddd}
button{font:inherit;padding:12px 18px;border:0;background:#e76f51;color:#fff}ul{padding:0}</style>
<header><h1>Lentil soup</h1><p>Serves <b id="n">4</b></p></header>
<main><button id="more">One more person</button><ul id="list"></ul><div style="height:1200px"></div><p>The end of the design</p></main>
<script>let n=4;const draw=()=>{document.getElementById("n").textContent=n;
document.getElementById("list").innerHTML=[["Eggs",.5],["Flour",62.5],["Onions",.25]].map(([a,b])=>"<li><span>"+a+"</span><b>"+b*n+"</b></li>").join("")};
document.getElementById("more").onclick=()=>{n++;draw()};draw()</script>`;

const SKETCH = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 420"><rect width="640" height="420" fill="#fbf6ec"/>
<g fill="none" stroke="#264653" stroke-width="6"><rect x="60" y="60" width="220" height="300" rx="12"/><rect x="360" y="60" width="220" height="300" rx="12"/><path d="M295 210h50m-16-14 16 14-16 14"/></g>
<g font-family="sans-serif" font-size="30" fill="#264653"><text x="95" y="220">1.5 eggs</text><text x="395" y="220">1 to 2 eggs</text></g></svg>`;

const page = (type: string, content: string) => `data:${type};charset=utf-8,${encodeURIComponent(content)}`;

const document = (
  id: string, path: string, kind: PadDocument["kind"], text: string,
): DemoFile<PadDocument> => ({
  shown: {
    id, path, kind, label: path.replace(/^.*\/|\.\w+$/g, ""), version: "1",
    address: kind === "html" ? page("text/html", text) : `demo:${id}`,
  },
  text,
});

const attachment = (
  id: string, name: string, size: number, opens: PadAttachment["opens"], text = "",
): DemoFile<PadAttachment> => ({
  shown: {
    id, name, size, opens, version: null,
    address: opens === "image" ? page("image/svg+xml", text) : `demo:${id}`,
  },
  text,
});

export const demoFiles = () => [
  document("doc-spec", "SPEC.md", "markdown", SPEC),
  document("doc-design", "rounding.html", "html", DESIGN),
  document("doc-notes", "notes/cooks.md", "markdown", "Mara: nobody buys half an egg. Say 1 to 2 and let people choose.\n"),
];

export const demoAttachments = () => [
  attachment("att-sketch", "sketch.svg", 48_213, "image", SKETCH),
  attachment("att-log", "shopping-list.txt", 1_240, "text", "3 lentils\n1.5 eggs\n187.5 g flour\n"),
  attachment("att-cad", "kitchen-scale.step", 5_842_100, null),
];

/** What someone at the Mac wrote meanwhile. */
export const CHANGED_SPEC: FileText = {
  text: SPEC.replace("to the nearest 5 g, and to 10 g above 100 g", "to the nearest 10 g, always"),
  version: "1-from-the-mac",
};
