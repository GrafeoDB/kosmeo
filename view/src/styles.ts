// kosmeo-view/styles: the views' stylesheet as a module, for a registry that serves modules only (JSR) or a page that
// adds its styles at run time. On npm, kosmeo-view/style.css is the same CSS as a file.
import css from "./kosmeo-view.css?inline";

/** The views' stylesheet, the CSS kosmeo-view/style.css holds. */
export const STYLES: string = css;

export interface InjectStylesOptions {
  /** The document to style; the page's by default. */
  document?: Document;
  /** The nonce a Content Security Policy's `style-src` asks of an inline style. */
  nonce?: string;
}

/**
 * Adds the views' stylesheet to the document, once: first in its head, so the page's own styles come after it and win.
 * Returns the style element, the one already there on a second call, or null without a document (server rendering).
 */
export function injectStyles(options: InjectStylesOptions = {}): HTMLStyleElement | null {
  const doc = options.document ?? (typeof document === "undefined" ? undefined : document);
  if (!doc) return null;
  const found = doc.head.querySelector<HTMLStyleElement>("style[data-kosmeo-view]");
  if (found) return found;
  const style = doc.createElement("style");
  style.setAttribute("data-kosmeo-view", "");
  if (options.nonce) style.nonce = options.nonce;
  style.textContent = STYLES;
  doc.head.prepend(style);
  return style;
}
