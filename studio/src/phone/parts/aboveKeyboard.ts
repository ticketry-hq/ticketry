/**
 * Keeps the app above an iPhone's or iPad's keyboard.
 *
 * iOS lays its keyboard over the page and tells it nothing but a smaller
 * visual viewport, then scrolls the page to show the field. The app is one
 * fixed screen with the reply box at its foot, so it takes the smaller height
 * itself (`--visible-height` in `phone.css`) and undoes the scroll.
 */

/** Less than any keyboard, more than a browser's own moving bars. */
const KEYBOARD_AT_LEAST = 120;

/** False with a hardware keyboard, whose bar of suggestions is lower than any keyboard. */
export const isScreenKeyboardUp = () => document.documentElement.classList.contains("keyboard-up");

export function stayAboveKeyboard(page: Window = window): () => void {
  const viewport = page.visualViewport;
  if (!viewport) return () => {};
  const { documentElement } = page.document;
  const fit = () => {
    // A pinch also shrinks the viewport, and must not shrink the app.
    const covered = viewport.scale === 1 ? page.innerHeight - viewport.height : 0;
    if (covered < KEYBOARD_AT_LEAST) {
      documentElement.style.removeProperty("--visible-height");
      documentElement.classList.remove("keyboard-up");
      return;
    }
    documentElement.style.setProperty("--visible-height", `${viewport.height}px`);
    documentElement.classList.add("keyboard-up");
    if (viewport.offsetTop > 0 || page.scrollY > 0) page.scrollTo(0, 0);
  };
  viewport.addEventListener("resize", fit);
  viewport.addEventListener("scroll", fit);
  fit();
  return () => {
    viewport.removeEventListener("resize", fit);
    viewport.removeEventListener("scroll", fit);
  };
}
