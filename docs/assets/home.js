// Mounts the live stage on the home page, once per visit: Zensical's instant navigation swaps the page content
// without reloading, so each new page unmounts the previous stage before looking for a new one.
import { mount } from "./stage.js";

let unmount = null;
function start() {
  unmount?.();
  unmount = null;
  const root = document.querySelector("[data-stage]");
  if (root) unmount = mount(root, { base: new URL(root.dataset.base, document.baseURI).href.replace(/\/$/, "") });
}
if (window.document$) window.document$.subscribe(start);
else start();
