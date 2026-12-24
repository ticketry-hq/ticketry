import DOMPurify from "isomorphic-dompurify";
import { Marked } from "marked";
import { memo, useMemo } from "react";

/**
 * Ticket descriptions and agent messages, as safe HTML.
 *
 * Not `features/documents/markdown`: that one leaves links and images in,
 * which here would replace the app or load from the internet, and it leaves
 * out tables, which agents write often.
 */
const markdown = new Marked({
  gfm: true,
  breaks: true,
  renderer: {
    // Nothing opens from the phone yet, so a link is its words and an image its caption.
    link({ tokens }) {
      return this.parser.parseInline(tokens);
    },
    image({ text }) {
      return text ? `[${escapeHtml(text)}]` : "[image]";
    },
    checkbox({ checked }) {
      return checked ? "\u2611 " : "\u2610 ";
    },
    // Wide tables scroll by themselves instead of widening the page.
    table(token) {
      const row = (cells: typeof token.header, tag: "th" | "td") =>
        `<tr>${cells.map((cell) => `<${tag}>${this.parser.parseInline(cell.tokens)}</${tag}>`).join("")}</tr>`;
      return `<div><table><thead>${row(token.header, "th")}</thead><tbody>${token.rows
        .map((cells) => row(cells, "td"))
        .join("")}</tbody></table></div>`;
    },
  },
});

const ALLOWED_TAGS = [
  "p", "br", "hr", "strong", "b", "em", "i", "u", "s", "del", "code", "pre", "blockquote",
  "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "li", "div", "span", "sub", "sup",
  "table", "thead", "tbody", "tr", "th", "td", "details", "summary", "kbd",
];

function escapeHtml(text: string): string {
  return text.replace(/[&<>"]/g, (character) => `&#${character.charCodeAt(0)};`);
}

export function safeMarkdown(source: string): string {
  return DOMPurify.sanitize(markdown.parse(source, { async: false }), {
    ALLOWED_TAGS,
    // No class: text from a ticket must not be able to dress up as the app.
    ALLOWED_ATTR: ["start"],
  });
}

export const Markdown = memo(function Markdown({ text }: { text: string }) {
  const html = useMemo(() => safeMarkdown(text), [text]);
  return <div className="md" dangerouslySetInnerHTML={{ __html: html }} />;
});
