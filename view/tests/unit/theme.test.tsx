import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ThemeProvider, ThemeSwitch, useTheme } from "../../src/index.js";
import { DARK, LIGHT } from "../../src/theme/palette.js";

function Probe({ onPalette }: { onPalette: (p: unknown) => void }) {
  onPalette(useTheme().palette);
  return null;
}

beforeEach(() => {
  localStorage.clear();
  delete document.documentElement.dataset.theme;
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("theme", () => {
  it("opens dark by default", () => {
    render(
      <ThemeProvider>
        <ThemeSwitch />
      </ThemeProvider>,
    );
    expect(document.documentElement.dataset.theme).toBe("dark");
  });

  it("a new storageKey brings that key's stored theme", () => {
    localStorage.setItem("studio-theme", "light");
    const { rerender } = render(
      <ThemeProvider>
        <ThemeSwitch />
      </ThemeProvider>,
    );
    expect(document.documentElement.dataset.theme).toBe("dark");
    rerender(
      <ThemeProvider storageKey="studio-theme">
        <ThemeSwitch />
      </ThemeProvider>,
    );
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("restores a stored light theme", () => {
    localStorage.setItem("kosmeo-view-theme", "light");
    render(
      <ThemeProvider>
        <ThemeSwitch />
      </ThemeProvider>,
    );
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("switch toggles, stores, and relabels", async () => {
    render(
      <ThemeProvider>
        <ThemeSwitch />
      </ThemeProvider>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Switch to light theme" }));
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(localStorage.getItem("kosmeo-view-theme")).toBe("light");
    expect(screen.getByRole("button", { name: "Switch to dark theme" })).toBeInTheDocument();
  });

  it("palette follows the theme", async () => {
    let palette: unknown;
    render(
      <ThemeProvider>
        <Probe onPalette={(p) => (palette = p)} />
        <ThemeSwitch />
      </ThemeProvider>,
    );
    expect(palette).toBe(DARK);
    await userEvent.click(screen.getByRole("button"));
    expect(palette).toBe(LIGHT);
  });

  it("storage blocked: opens dark and the switch still works", async () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    render(
      <ThemeProvider>
        <ThemeSwitch />
      </ThemeProvider>,
    );
    expect(document.documentElement.dataset.theme).toBe("dark");
    await act(async () => {
      await userEvent.click(screen.getByRole("button", { name: "Switch to light theme" }));
    });
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("palettes replaces the colours", async () => {
    const dummy = { light: { ...LIGHT, background: "light-dummy" }, dark: { ...DARK, background: "dark-dummy" } };
    let palette: unknown;
    render(
      <ThemeProvider palettes={dummy}>
        <Probe onPalette={(p) => (palette = p)} />
        <ThemeSwitch />
      </ThemeProvider>,
    );
    expect(palette).toBe(dummy.dark);
    await userEvent.click(screen.getByRole("button", { name: "Switch to light theme" }));
    expect(palette).toBe(dummy.light);
  });
});
