import type { PadAttachment } from "./documentsData";

/** What the Mac names as an image when it sends one. */
const IMAGES = /\.(png|jpe?g|gif|webp|svg|ico)$/i;
const TEXTS = /\.(txt|log|json|csv|tsv|xml|ya?ml|toml|css|m?js|tsx?|diff|patch)$/i;
/** More text than this would hold up the page. */
const LARGEST_TEXT = 2 * 1024 * 1024;

export function attachmentOpens(name: string, mimeType: string, size: number | null): PadAttachment["opens"] {
  if (IMAGES.test(name)) return "image";
  if (/\.html$/i.test(name)) return "html";
  if ((size ?? 0) > LARGEST_TEXT) return null;
  if (/\.(md|markdown)$/i.test(name)) return "markdown";
  return TEXTS.test(name) || mimeType === "text/plain" ? "text" : null;
}
