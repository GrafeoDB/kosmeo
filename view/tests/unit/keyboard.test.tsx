// Keyboard, focus and ARIA of the parts built on UI SDK: the label style popover
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef, useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CategoryProvider, LabelStylePopover, LabelSwatch, ThemeProvider } from "../../src/index.js";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function wrap(ui: React.ReactNode) {
  return render(
    <ThemeProvider>
      <CategoryProvider>{ui}</CategoryProvider>
    </ThemeProvider>,
  );
}

describe("label style popover", () => {
  const swatch = () => screen.getByRole("button", { name: "Change style of Person" });
  const dialog = () => screen.queryByRole("dialog", { name: "Style of Person" });

  it("the swatch says it opens a dialog and whether it is open; focus starts on the current colour", async () => {
    const user = userEvent.setup();
    wrap(<LabelSwatch category="Person" />);
    expect(swatch()).toHaveAttribute("aria-haspopup", "dialog");
    expect(swatch()).toHaveAttribute("aria-expanded", "false");
    await user.click(swatch());
    expect(swatch()).toHaveAttribute("aria-expanded", "true");
    const popover = dialog()!;
    expect(popover).toHaveClass("gu-style-popover");
    // The first checked radio is the current colour
    const current = within(popover).getAllByRole("radio", { checked: true })[0];
    expect(current).toHaveClass("gu-style-colour");
    await waitFor(() => expect(current).toHaveFocus());
    expect(
      within(popover)
        .getAllByRole("radiogroup")
        .map((g) => g.textContent),
    ).toHaveLength(2);
  });

  it("a second click on the swatch closes it for good, with focus on the swatch", async () => {
    const user = userEvent.setup();
    wrap(<LabelSwatch category="Person" />);
    await user.click(swatch());
    await waitFor(() => expect(within(dialog()!).getAllByRole("radio", { checked: true })[0]).toHaveFocus());
    await user.click(swatch());
    await waitFor(() => expect(dialog()).toBeNull());
    expect(swatch()).toHaveAttribute("aria-expanded", "false");
    // Focus returns after the close, in an effect or a later task: wait for it
    await waitFor(() => expect(swatch()).toHaveFocus());
  });

  it("Escape closes it and returns focus to the swatch; Enter on the swatch opens it again, with four tab stops", async () => {
    const user = userEvent.setup();
    wrap(<LabelSwatch category="Person" />);
    await user.click(swatch());
    await waitFor(() => expect(within(dialog()!).getAllByRole("radio", { checked: true })[0]).toHaveFocus());
    await user.keyboard("{Escape}");
    await waitFor(() => expect(dialog()).toBeNull());
    // Focus returns after the close, in an effect or a later task: wait for it
    await waitFor(() => expect(swatch()).toHaveFocus());

    await user.keyboard("{Enter}");
    const popover = await screen.findByRole("dialog", { name: "Style of Person" });
    await waitFor(() => expect(within(popover).getAllByRole("radio", { checked: true })[0]).toHaveFocus());
    // Colour, caption, size, Reset: one stop per group (Tab out of either end needs layout: the end-to-end tests)
    await user.tab();
    expect(within(popover).getByRole("combobox")).toHaveFocus();
    await user.tab();
    expect(within(popover).getByRole("radio", { name: "Automatic" })).toHaveFocus();
    await user.tab();
    expect(within(popover).getByRole("button", { name: "Reset" })).toHaveFocus();
  });

  it("on its own, it calls onClose on Escape and hands focus to its anchor", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    function Own() {
      const anchor = useRef<HTMLButtonElement>(null);
      const [open, setOpen] = useState(true);
      return (
        <>
          <button ref={anchor} type="button">
            my swatch
          </button>
          {open ? (
            <LabelStylePopover
              category="Person"
              anchor={anchor}
              onClose={() => {
                onClose();
                setOpen(false);
              }}
            />
          ) : null}
        </>
      );
    }
    wrap(<Own />);
    const popover = await screen.findByRole("dialog", { name: "Style of Person" });
    await waitFor(() => expect(within(popover).getByRole("radio", { name: "Other" })).toHaveFocus());
    await user.keyboard("{Escape}");
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(dialog()).toBeNull();
    // Focus returns after the close, in an effect or a later task: wait for it
    await waitFor(() => expect(screen.getByRole("button", { name: "my swatch" })).toHaveFocus());
  });

  it("opens past the end of the swatch's row, level with the swatch, and on the start side when the end has no room", async () => {
    const user = userEvent.setup();
    // jsdom has no layout: a 1024 by 768 viewport, and the boxes below
    for (const [name, value] of [
      ["clientWidth", 1024],
      ["clientHeight", 768],
    ] as const) {
      vi.spyOn(document.documentElement, name, "get").mockReturnValue(value);
    }
    let row = new DOMRect(90, 195, 200, 30);
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      if (this.classList.contains("gu-swatch-button")) return new DOMRect(row.left + 10, 200, 20, 20);
      if (this.tagName === "LI") return row;
      if (this.classList.contains("gu-style-popover")) return new DOMRect(0, 0, 248, 300);
      return new DOMRect(0, 0, 0, 0);
    });
    for (const [name, value] of [
      ["offsetWidth", 248],
      ["offsetHeight", 300],
    ] as const) {
      vi.spyOn(HTMLElement.prototype, name, "get").mockImplementation(function (this: HTMLElement) {
        return this.classList.contains("gu-style-popover") ? value : 0;
      });
    }
    wrap(
      <ul>
        <li>
          <LabelSwatch category="Person" />
          Person
        </li>
      </ul>,
    );
    await user.click(swatch());
    let popover = dialog()!;
    await waitFor(() => expect(popover.style.left).toBe(`${row.right + 8}px`));
    // Level: 18px above the swatch's middle
    expect(popover.style.top).toBe(`${210 - 18}px`);
    await user.click(swatch());
    await waitFor(() => expect(dialog()).toBeNull());

    row = new DOMRect(1024 - 210, 195, 200, 30);
    await user.click(swatch());
    popover = dialog()!;
    await waitFor(() => expect(popover.style.left).toBe(`${row.left - 8 - 248}px`));
  });
});
