import { readFileSync } from "node:fs";
import path from "node:path";
import { afterEach, expect, it } from "vitest";
import { injectStyles, STYLES } from "../../src/styles.ts";

const json = (file: string) => JSON.parse(readFileSync(path.join(import.meta.dirname, "../..", file), "utf8"));

afterEach(() => document.head.querySelectorAll("style[data-kosmeo-view]").forEach((style) => style.remove()));

it("ships the stylesheet on both registries: a module on JSR and npm, the file on npm", () => {
  expect(json("jsr.json").exports["./styles"]).toBe("./dist/styles.js");
  expect(json("package.json").exports["./styles"]).toEqual({ types: "./dist/types/styles.d.ts", import: "./dist/styles.js" });
  expect(json("package.json").exports["./style.css"]).toBe("./dist/style.css");
});

it("carries the views' rules, the ui-sdk layer first", () => {
  expect(
    STYLES.replace(/\/\*[\s\S]*?\*\//g, "")
      .trimStart()
      .startsWith("@layer ui-sdk"),
  ).toBe(true);
  for (const rule of [".gu-graph", ".gu-graph3d", ".gu-button", ".gu-state-note", ".gu-theme-switch", ".gu-swatch-button"]) expect(STYLES).toContain(rule);
});

it("adds the stylesheet once, first in the head, with the nonce given", () => {
  const own = document.createElement("style");
  document.head.append(own);
  const style = injectStyles({ nonce: "abc" });
  expect(style).not.toBeNull();
  expect(document.head.firstElementChild).toBe(style);
  expect(style!.nonce).toBe("abc");
  expect(style!.textContent).toBe(STYLES);
  expect(injectStyles()).toBe(style);
  expect(document.head.querySelectorAll("style[data-kosmeo-view]")).toHaveLength(1);
  own.remove();
});
