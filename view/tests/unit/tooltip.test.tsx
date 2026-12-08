import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Button, CategoryProvider, ThemeProvider, ThemeSwitch, Tooltip, ZoomControls } from "../../src/index.js";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const tip = () => document.querySelector<HTMLElement>('[role="tooltip"]');
const isOpen = () => tip()?.hasAttribute("data-open") ?? false;

describe("Tooltip", () => {
  const setup = () =>
    render(
      <>
        <button type="button">before</button>
        <Tooltip content="Anyone with the link can view">
          <button type="button">Share</button>
        </Tooltip>
      </>,
    );

  it("is the trigger's description, in the page before it opens", () => {
    setup();
    expect(screen.getByRole("button", { name: "Share" })).toHaveAccessibleDescription("Anyone with the link can view");
    expect(isOpen()).toBe(false);
  });

  it("opens on keyboard focus and Escape hides it, leaving focus on the trigger", async () => {
    setup();
    await userEvent.tab();
    await userEvent.tab();
    const share = screen.getByRole("button", { name: "Share" });
    expect(share).toHaveFocus();
    expect(isOpen()).toBe(true);
    await userEvent.keyboard("{Escape}");
    expect(isOpen()).toBe(false);
    expect(share).toHaveFocus();
  });

  it("opens when the pointer rests on the trigger", async () => {
    setup();
    await userEvent.hover(screen.getByRole("button", { name: "Share" }));
    await vi.waitFor(() => expect(isOpen()).toBe(true), { timeout: 2000 });
  });

  it("Escape hides one the pointer opened, while focus stays where it is", async () => {
    setup();
    const before = screen.getByRole("button", { name: "before" });
    before.focus();
    await userEvent.hover(screen.getByRole("button", { name: "Share" }));
    await vi.waitFor(() => expect(isOpen()).toBe(true), { timeout: 2000 });
    await userEvent.keyboard("{Escape}");
    expect(isOpen()).toBe(false);
    expect(before).toHaveFocus();
  });

  it("switched off, a label tooltip still names its control", () => {
    render(
      <Tooltip content="Plus" type="label" disabled>
        <button type="button">+</button>
      </Tooltip>,
    );
    expect(screen.getByRole("button", { name: "Plus" })).toBeInTheDocument();
  });

  it("names a trigger as its label, when asked", () => {
    render(
      <Tooltip content="Zoom in" type="label">
        <button type="button">+</button>
      </Tooltip>,
    );
    expect(screen.getByRole("button", { name: "Zoom in" })).not.toHaveAccessibleDescription("Zoom in");
  });
});

describe("disabledReason", () => {
  it("a Button stays focusable, ignores clicks and says why", async () => {
    const onClick = vi.fn();
    render(
      <Button disabled disabledReason="Load a database first." onClick={onClick}>
        Clear database
      </Button>,
    );
    const button = screen.getByRole("button", { name: "Clear database" });
    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(button).not.toBeDisabled();
    expect(button).toHaveAccessibleDescription("Load a database first.");
    await userEvent.click(button);
    expect(button).toHaveFocus();
    await userEvent.keyboard("{Enter} ");
    expect(onClick).not.toHaveBeenCalled();
    button.blur();
    await userEvent.tab();
    expect(button).toHaveFocus();
  });

  it("a submit Button with a reason does not submit its form", async () => {
    const onSubmit = vi.fn((e: { preventDefault(): void }) => e.preventDefault());
    render(
      <form onSubmit={onSubmit}>
        <Button type="submit" disabled disabledReason="Fill in a name.">
          Save
        </Button>
      </form>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("Enter in a field of a form whose default button is disabled with a reason does not submit it", async () => {
    const onSubmit = vi.fn((e: { preventDefault(): void }) => e.preventDefault());
    render(
      <form onSubmit={onSubmit}>
        <input aria-label="Name" />
        <Button type="submit" disabled disabledReason="Fill in a name.">
          Save
        </Button>
      </form>,
    );
    await userEvent.type(screen.getByRole("textbox", { name: "Name" }), "{Enter}");
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("a press on a Button disabled with a reason shows the reason, and a second press hides it", () => {
    render(
      <Button disabled disabledReason="Load a database first.">
        Clear database
      </Button>,
    );
    const button = screen.getByRole("button", { name: "Clear database" });
    fireEvent.click(button);
    expect(isOpen()).toBe(true);
    fireEvent.click(button);
    expect(isOpen()).toBe(false);
  });

  it("a press keeps a reason that hover or keyboard focus opened, and closes only one a press opened", async () => {
    render(
      <Button disabled disabledReason="Load a database first.">
        Clear database
      </Button>,
    );
    const button = screen.getByRole("button", { name: "Clear database" });
    await userEvent.hover(button);
    await vi.waitFor(() => expect(isOpen()).toBe(true), { timeout: 2000 });
    fireEvent.click(button);
    expect(isOpen()).toBe(true);
    await userEvent.unhover(button);
    await userEvent.keyboard("{Escape}");
    expect(isOpen()).toBe(false);
    button.blur();
    await userEvent.tab();
    expect(isOpen()).toBe(true);
    await userEvent.keyboard("{Enter}");
    expect(isOpen()).toBe(true);
  });

  it("a reason a press opened is closed when the control turns enabled, and does not come back on its own", () => {
    const draw = (disabled: boolean) => (
      <Button disabled={disabled} disabledReason="Load a database first.">
        Clear database
      </Button>
    );
    const view = render(draw(true));
    fireEvent.click(screen.getByRole("button", { name: "Clear database" }));
    expect(isOpen()).toBe(true);
    act(() => view.rerender(draw(false)));
    expect(isOpen()).toBe(false);
    act(() => view.rerender(draw(true)));
    expect(isOpen()).toBe(false);
  });

  it("an enabled control with a reason points its description at nothing that is missing", () => {
    render(
      <Button disabledReason="Load a database first." aria-describedby={undefined}>
        Clear database
      </Button>,
    );
    const ids = screen.getByRole("button", { name: "Clear database" }).getAttribute("aria-describedby")?.split(/\s+/) ?? [];
    for (const id of ids) expect(document.getElementById(id), id).not.toBeNull();
  });

  it("without disabled, the reason is not read and the button works", async () => {
    const onClick = vi.fn();
    render(
      <Button disabledReason="Load a database first." onClick={onClick}>
        Clear database
      </Button>,
    );
    const button = screen.getByRole("button", { name: "Clear database" });
    expect(button).not.toHaveAttribute("aria-disabled");
    expect(button).not.toHaveAccessibleDescription("Load a database first.");
    await userEvent.click(button);
    expect(onClick).toHaveBeenCalledOnce();
  });
});

describe("a control whose disabled state flips keeps focus", () => {
  const parts = {
    Button: (disabled: boolean) => (
      <Button disabled={disabled} disabledReason="Load a database first.">
        Clear database
      </Button>
    ),
  };
  const names = { Button: "Clear database" };

  for (const [part, draw] of Object.entries(parts) as [keyof typeof parts, (d: boolean) => React.ReactElement][]) {
    it(`${part}: enabled to disabled and back, the same element keeps focus`, () => {
      const view = render(draw(false));
      const control = screen.getByRole("button", { name: names[part] });
      control.focus();
      act(() => view.rerender(draw(true)));
      expect(screen.getByRole("button", { name: names[part] })).toBe(control);
      expect(control).toHaveFocus();
      act(() => view.rerender(draw(false)));
      expect(screen.getByRole("button", { name: names[part] })).toBe(control);
      expect(control).toHaveFocus();
      // Enabled, the reason is neither read nor shown
      expect(control).not.toHaveAccessibleDescription(/Load a database first|holds LPG/);
    });
  }
});

describe("the package's icon controls", () => {
  it("carry no title, keep their names and show them as tooltips", () => {
    render(
      <ThemeProvider>
        <CategoryProvider>
          <ZoomControls onZoomIn={() => {}} onZoomOut={() => {}} onFit={() => {}} />
          <ThemeSwitch />
        </CategoryProvider>
      </ThemeProvider>,
    );
    const names = ["Zoom in", "Zoom out", "Fit to view"];
    for (const name of names) {
      const button = screen.getByRole("button", { name });
      expect(button, name).not.toHaveAttribute("title");
    }
    const theme = document.querySelector(".gu-theme-switch")!;
    expect(theme).not.toHaveAttribute("title");
    const tips = [...document.querySelectorAll('[role="tooltip"]')].map((t) => t.textContent);
    for (const name of names) expect(tips).toContain(name);
    expect(tips).toContain(theme.getAttribute("aria-label"));
  });
});
