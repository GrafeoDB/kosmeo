import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PRESETS, ThemeProvider, ThemeSwitch, useTheme } from "../../src/index.js";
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
    expect(palette).toEqual(DARK);
    await userEvent.click(screen.getByRole("button"));
    expect(palette).toEqual(LIGHT);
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

  it("a preset by name colours the canvases and sets its tokens on the kit's root, in both themes", async () => {
    let palette: Record<string, unknown> | undefined;
    render(
      <ThemeProvider preset="print">
        <Probe onPalette={(p) => (palette = p as never)} />
        <ThemeSwitch />
      </ThemeProvider>,
    );
    const root = document.querySelector<HTMLElement>(".gu-theme")!;
    expect(root.dataset.preset).toBe("print");
    expect(palette!.background).toBe(PRESETS.print.dark.background);
    expect(root.style.getPropertyValue("--gu-background")).toBe(PRESETS.print.dark.tokens.background);
    await userEvent.click(screen.getByRole("button", { name: "Switch to light theme" }));
    expect(palette!.data).toEqual(PRESETS.print.light.data);
    expect(root.style.getPropertyValue("--gu-data-1")).toBe(PRESETS.print.light.data[0]);
  });

  it("an app's own preset takes kosmeo's for what it leaves out; kosmeo is the default", () => {
    let palette: Record<string, unknown> | undefined;
    const view = render(
      <ThemeProvider preset={{ name: "mine", dark: { background: "#123456" } }}>
        <Probe onPalette={(p) => (palette = p as never)} />
      </ThemeProvider>,
    );
    expect(palette!.background).toBe("#123456");
    expect(palette!.surface).toBe(PRESETS.kosmeo.dark.surface);
    expect(document.querySelector<HTMLElement>(".gu-theme")!.style.getPropertyValue("--gu-background")).toBe("#123456");
    view.unmount();
    render(
      <ThemeProvider>
        <Probe onPalette={(p) => (palette = p as never)} />
      </ThemeProvider>,
    );
    expect(document.querySelector<HTMLElement>(".gu-theme")!.dataset.preset).toBe("kosmeo");
    expect(palette).toEqual(DARK);
    expect(DARK.data).toEqual(PRESETS.kosmeo.dark.data);
  });
});
