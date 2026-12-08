import "@testing-library/jest-dom/vitest";

// UI SDK's popups and exit animations call browser APIs jsdom lacks: these stubs let a popup render, without the
// native top layer or animations (the end-to-end tests cover those in a browser). The server-rendering test has no DOM
if (typeof HTMLElement !== "undefined") {
  HTMLElement.prototype.showPopover ??= function () {};
  HTMLElement.prototype.hidePopover ??= function () {};
  Element.prototype.getAnimations ??= () => [];
  document.head.append(Object.assign(document.createElement("style"), { textContent: "[popover] { display: block !important }" }));
}
