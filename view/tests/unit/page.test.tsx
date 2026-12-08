import { cleanup, render, screen } from "@testing-library/react";
import { readFileSync } from "node:fs";
import path from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { Button } from "../../src/index.js";

afterEach(cleanup);

const css = readFileSync(path.resolve(import.meta.dirname, "../../src/page/page.css"), "utf8");

/** The declarations of the first rule whose selector list is exactly `selector`. */
function rule(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  // A rule starts the file, or follows another rule's } or a comment's */
  const found = css.match(new RegExp(`(?:^|\\}|\\*/)\\s*${escaped}\\s*\\{([^}]*)\\}`));
  if (!found) throw new Error(`no rule for ${selector}`);
  return found[1];
}

describe("Button", () => {
  it("is a 28px control with the control radius", () => {
    expect(rule(".gu-button")).toMatch(/height:\s*var\(--gu-density-compact-control\)/);
    expect(rule(".gu-button")).toMatch(/border-radius:\s*var\(--gu-radius-control\)/);
  });

  it("danger button uses the destructive token, outlined on the surface", () => {
    render(<Button variant="danger">Delete database</Button>);
    expect(screen.getByRole("button", { name: "Delete database" })).toHaveClass("gu-button", "gu-button-danger");
    const danger = rule(".gu-button-danger");
    expect(danger).toMatch(/color:\s*var\(--gu-destructive\)/);
    expect(danger).toMatch(/border-color:\s*var\(--gu-destructive\)/);
    expect(danger).toMatch(/background:\s*var\(--gu-surface\)/);
    // Never a red fill, on hover either
    expect(css).not.toMatch(/background(-color)?:\s*var\(--gu-destructive\)/);
  });

  it("defaults to type=button and the secondary look", () => {
    render(<Button>Copy</Button>);
    const button = screen.getByRole("button", { name: "Copy" });
    expect(button).toHaveAttribute("type", "button");
    expect(button).toHaveClass("gu-button-secondary");
  });
});
