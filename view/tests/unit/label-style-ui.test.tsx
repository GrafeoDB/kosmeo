import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useEffect, useLayoutEffect } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CategoryProvider, DARK, LabelSwatch, Legend, LIGHT, ThemeProvider, useCategories, type GraphData, type LabelStyles } from "../../src/index.js";

afterEach(cleanup);

const LABELS = [
  { name: "Person", count: 5 },
  { name: "Company", count: 3 },
];
const RESULT: GraphData = {
  nodes: [
    { id: "a", labels: ["Person"], properties: { name: "Richard", email: "r@example.org" } },
    { id: "b", labels: ["Person"], properties: { name: "Gilfoyle", age: 41 } },
    { id: "c", labels: ["Company"], properties: { name: "Pied Piper" } },
  ],
  edges: [],
};

function Assign({ result }: { result: GraphData }) {
  const { assignFrom } = useCategories();
  useEffect(() => assignFrom(result), [assignFrom, result]);
  return null;
}

const COUNTS = new Map(LABELS.map(({ name, count }) => [name, count]));

/** One swatch per label in a list named "Labels", coloured from the counts, as an app's schema list shows them. */
function Labels() {
  const { assignCounts } = useCategories();
  useLayoutEffect(() => assignCounts(COUNTS), [assignCounts]);
  return (
    <ul aria-label="Labels">
      {LABELS.map(({ name, count }) => (
        <li key={name}>
          <LabelSwatch category={name} />
          {name}
          {count}
        </li>
      ))}
    </ul>
  );
}

type Api = ReturnType<typeof useCategories>;

/** Hands the categories API out to the test, after each render. */
function Probe({ onApi }: { onApi(api: Api): void }) {
  const api = useCategories();
  useEffect(() => onApi(api));
  return null;
}

function show({ initialStyles, result, shapes, preset }: { initialStyles?: LabelStyles; result?: GraphData; shapes?: boolean; preset?: "print" } = {}) {
  const onStylesChange = vi.fn<(styles: LabelStyles) => void>();
  const box: { api?: Api } = {};
  const view = render(
    <ThemeProvider preset={preset}>
      <CategoryProvider initialStyles={initialStyles} onStylesChange={onStylesChange} shapes={shapes}>
        <Probe
          onApi={(api) => {
            box.api = api;
          }}
        />
        {result ? <Assign result={result} /> : null}
        <Labels />
        <Legend
          entries={[
            { category: "Person", name: "Person", count: 5, slot: 0 },
            { category: "Company", name: "Company", count: 3, slot: 1 },
            { category: null, name: "Other", count: 2, slot: null },
          ]}
        />
      </CategoryProvider>
    </ThemeProvider>,
  );
  return { ...view, onStylesChange, box };
}

const labelsList = () => screen.getByRole("list", { name: "Labels" });
const schemaSwatch = (name: string) => within(labelsList()).getByRole("button", { name: `Change style of ${name}` });
const legendSwatch = (name: string) => within(screen.getByRole("list", { name: "Legend" })).getByRole("button", { name: `Change style of ${name}` });
/** The colour a swatch shows, as the token it reads. */
const colourOf = (button: HTMLElement) => button.querySelector<HTMLElement>(".gu-legend-swatch")!.style.getPropertyValue("--gu-swatch");
const lastStyles = (fn: ReturnType<typeof vi.fn>) => fn.mock.calls.at(-1)?.[0];

function open(name = "Person") {
  fireEvent.click(schemaSwatch(name));
  return screen.getByRole("dialog", { name: `Style of ${name}` });
}

describe("label shapes", () => {
  it("a swatch takes its label's shape, as its nodes are drawn; a circle carries none", () => {
    show({ initialStyles: { Person: { shape: "square" }, Company: { shape: "diamond" } } });
    const shapeOf = (name: string) => schemaSwatch(name).querySelector(".gu-legend-swatch")!.getAttribute("data-shape");
    expect([shapeOf("Person"), shapeOf("Company")]).toEqual(["square", "diamond"]);
    act(() => {});
    cleanup();
    show();
    expect(schemaSwatch("Person").querySelector(".gu-legend-swatch")).not.toHaveAttribute("data-shape");
  });

  it("under print, a swatch takes the preset's shape for its slot, below the label's own", () => {
    show({ preset: "print" });
    const shapeOf = (name: string) => schemaSwatch(name).querySelector(".gu-legend-swatch")!.getAttribute("data-shape");
    // Person is in slot 0 (print's circle), Company in slot 1 (its square)
    expect([shapeOf("Person"), shapeOf("Company")]).toEqual([null, "square"]);
    act(() => {});
    cleanup();
    show({ preset: "print", initialStyles: { Company: { shape: "triangle" } } });
    expect(shapeOf("Company")).toBe("triangle");
  });

  it("under print, the Shape group checks the preset's shape, and picking it keeps no shape of the label's own", () => {
    const { onStylesChange } = show({ preset: "print", shapes: true });
    const group = within(open("Company")).getByRole("radiogroup", { name: "Shape" });
    expect(within(group).getByRole("radio", { name: "Square" })).toHaveAttribute("aria-checked", "true");
    fireEvent.click(within(group).getByRole("radio", { name: "Circle" }));
    expect(lastStyles(onStylesChange)).toEqual({ Company: { shape: "circle" } });
    fireEvent.click(within(group).getByRole("radio", { name: "Square" }));
    expect(lastStyles(onStylesChange)).toEqual({});
  });

  it("the style popover has no Shape group unless the provider asks for shapes", () => {
    show();
    expect(within(open()).queryByRole("radiogroup", { name: "Shape" })).toBeNull();
  });

  it("with shapes, a Shape group of Circle, Square, Triangle and Diamond applies at once, with one tab stop, and Reset brings back the circle", () => {
    const { onStylesChange } = show({ shapes: true });
    const dialog = open();
    const group = within(dialog).getByRole("radiogroup", { name: "Shape" });
    const radios = within(group).getAllByRole("radio");
    expect(radios.map((r) => r.getAttribute("aria-label"))).toEqual(["Circle", "Square", "Triangle", "Diamond"]);
    expect(radios.map((r) => r.getAttribute("aria-checked"))).toEqual(["true", "false", "false", "false"]);
    expect(radios.filter((r) => r.tabIndex === 0)).toEqual([radios[0]]);
    // The arrows move focus only; Space applies
    fireEvent.keyDown(radios[0], { key: "ArrowRight" });
    expect(radios[1]).toHaveFocus();
    expect(onStylesChange).not.toHaveBeenCalled();
    fireEvent.keyDown(radios[1], { key: " " });
    expect(lastStyles(onStylesChange)).toEqual({ Person: { shape: "square" } });
    fireEvent.click(within(dialog).getByRole("radio", { name: "Diamond" }));
    expect(lastStyles(onStylesChange)).toEqual({ Person: { shape: "diamond" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Reset" }));
    expect(within(group).getByRole("radio", { name: "Circle" })).toHaveAttribute("aria-checked", "true");
  });

  it("a size in pixels checks no Size choice, and the Size group still has one tab stop", () => {
    show({ initialStyles: { Person: { size: 6 } } });
    const sizes = within(open()).getByRole("radiogroup", { name: "Size" });
    const radios = within(sizes).getAllByRole("radio");
    expect(radios.filter((r) => r.getAttribute("aria-checked") === "true")).toEqual([]);
    expect(radios.filter((r) => r.tabIndex === 0)).toEqual([radios[0]]);
  });
});

describe("LabelSwatch", () => {
  it("clicking the swatch opens the popover; Escape closes it and focus returns to the swatch", async () => {
    show();
    const dialog = open();
    expect(within(dialog).getByText("Colour")).toHaveClass("gu-eyebrow");
    expect(within(dialog).getByText("Caption")).toHaveClass("gu-eyebrow");
    expect(within(dialog).getByText("Size")).toHaveClass("gu-eyebrow");
    // Focus moves in once the popover is shown, a frame after it opens
    await waitFor(() => expect(within(dialog).getByRole("radio", { name: "Colour 1" })).toHaveFocus());
    fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(schemaSwatch("Person")).toHaveFocus();
  });

  it("a click outside closes the popover", () => {
    show();
    open();
    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("choosing colour 3 calls onStylesChange with slot 3 and repaints the legend swatch", () => {
    // "Colour 3" is the third data colour; the stored slot counts from 0, as the registry does
    const { onStylesChange } = show();
    expect(colourOf(legendSwatch("Person"))).toBe("var(--gu-data-1)");
    const dialog = open();
    fireEvent.click(within(dialog).getByRole("radio", { name: "Colour 3" }));
    expect(lastStyles(onStylesChange)).toEqual({ Person: { slot: 2 } });
    expect(colourOf(legendSwatch("Person"))).toBe("var(--gu-data-3)");
    expect(colourOf(schemaSwatch("Person"))).toBe("var(--gu-data-3)");
    expect(within(dialog).getByRole("radio", { name: "Colour 3" })).toHaveAttribute("aria-checked", "true");
    // The change applies at once: the popover stays open for the next one
    expect(screen.getByRole("dialog", { name: "Style of Person" })).toBeInTheDocument();
  });

  it("choosing a held colour swaps", () => {
    const { onStylesChange } = show();
    expect(colourOf(schemaSwatch("Company"))).toBe("var(--gu-data-2)");
    const dialog = open();
    fireEvent.click(within(dialog).getByRole("radio", { name: "Colour 2" }));
    expect(colourOf(schemaSwatch("Person"))).toBe("var(--gu-data-2)");
    expect(colourOf(schemaSwatch("Company"))).toBe("var(--gu-data-1)");
    expect(lastStyles(onStylesChange)).toEqual({ Person: { slot: 1 }, Company: { slot: 0 } });
  });

  it("a change made elsewhere moves the tab stop to the new choice", () => {
    const { box } = show();
    const dialog = open();
    const group = within(dialog).getByRole("radiogroup", { name: "Colour" });
    const radio = (name: string) => within(group).getByRole("radio", { name });
    // The keyboard rests on Colour 3 without applying it
    fireEvent.keyDown(radio("Colour 1"), { key: "ArrowRight" });
    fireEvent.keyDown(radio("Colour 2"), { key: "ArrowRight" });
    expect(radio("Colour 3")).toHaveAttribute("tabindex", "0");
    // Another control gives Person colour 6: the tab stop follows the checked choice
    act(() => box.api!.setStyle("Person", { slot: 5, size: "large" }));
    expect(radio("Colour 6")).toHaveAttribute("aria-checked", "true");
    expect(
      within(group)
        .getAllByRole("radio")
        .filter((r) => r.tabIndex === 0),
    ).toEqual([radio("Colour 6")]);
    const sizes = within(dialog).getByRole("radiogroup", { name: "Size" });
    expect(
      within(sizes)
        .getAllByRole("radio")
        .filter((r) => r.tabIndex === 0),
    ).toEqual([within(sizes).getByRole("radio", { name: "Large" })]);
  });

  it("arrow keys move focus within the colour radiogroup without changing any label; Space, Enter or a click applies", () => {
    const { onStylesChange, box } = show();
    const dialog = open();
    const group = within(dialog).getByRole("radiogroup", { name: "Colour" });
    const radio = (name: string) => within(group).getByRole("radio", { name });
    const tabStops = () =>
      within(group)
        .getAllByRole("radio")
        .filter((r) => r.tabIndex === 0);
    expect(radio("Colour 1")).toHaveAttribute("tabindex", "0");

    // Arrows (and Home, End) move focus only, with one tab stop that follows it
    fireEvent.keyDown(radio("Colour 1"), { key: "ArrowRight" });
    expect(radio("Colour 2")).toHaveFocus();
    expect(tabStops()).toEqual([radio("Colour 2")]);
    expect(radio("Colour 2")).toHaveAttribute("aria-checked", "false");
    expect(radio("Colour 1")).toHaveAttribute("aria-checked", "true");
    fireEvent.keyDown(radio("Colour 2"), { key: "ArrowLeft" });
    fireEvent.keyDown(document.activeElement!, { key: "ArrowLeft" });
    // Left of the first colour wraps to Other
    expect(radio("Other")).toHaveFocus();
    fireEvent.keyDown(radio("Other"), { key: "ArrowRight" });
    fireEvent.keyDown(document.activeElement!, { key: "End" });
    fireEvent.keyDown(document.activeElement!, { key: "Home" });
    expect(radio("Colour 1")).toHaveFocus();
    expect(onStylesChange).not.toHaveBeenCalled();
    expect([box.api!.registry.slot("Person"), box.api!.registry.slot("Company")]).toEqual([0, 1]);
    expect(colourOf(schemaSwatch("Company"))).toBe("var(--gu-data-2)");

    // Space applies the focused colour
    fireEvent.keyDown(radio("Colour 1"), { key: "End" });
    fireEvent.keyDown(document.activeElement!, { key: "ArrowLeft" });
    fireEvent.keyDown(radio("Colour 8"), { key: " " });
    expect(lastStyles(onStylesChange)).toEqual({ Person: { slot: 7 } });
    expect(radio("Colour 8")).toHaveAttribute("aria-checked", "true");
    expect(radio("Colour 8")).toHaveFocus();
    // Enter applies too
    fireEvent.keyDown(radio("Colour 8"), { key: "ArrowLeft" });
    fireEvent.keyDown(radio("Colour 7"), { key: "Enter" });
    expect(lastStyles(onStylesChange)).toEqual({ Person: { slot: 6 } });
    // And a click
    fireEvent.click(radio("Colour 4"));
    expect(lastStyles(onStylesChange)).toEqual({ Person: { slot: 3 } });
    expect(tabStops()).toEqual([radio("Colour 4")]);
    expect(box.api!.registry.slot("Company")).toBe(1);
  });

  it("Reset after a swap leaves no stale entry on the label that moved along", () => {
    const { onStylesChange } = show();
    const dialog = open();
    fireEvent.click(within(dialog).getByRole("radio", { name: "Colour 2" }));
    expect(lastStyles(onStylesChange)).toEqual({ Person: { slot: 1 }, Company: { slot: 0 } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Reset" }));
    expect(lastStyles(onStylesChange)).toEqual({});
    expect(colourOf(schemaSwatch("Person"))).toBe("var(--gu-data-1)");
    expect(colourOf(schemaSwatch("Company"))).toBe("var(--gu-data-2)");
  });

  it("setStyle with slot undefined puts the label back on its automatic colour", () => {
    const { box } = show();
    act(() => box.api!.setStyle("Person", { slot: 2, size: "large" }));
    expect(colourOf(schemaSwatch("Person"))).toBe("var(--gu-data-3)");
    act(() => box.api!.setStyle("Person", { slot: undefined }));
    expect(colourOf(schemaSwatch("Person"))).toBe("var(--gu-data-1)");
    expect(box.api!.styles).toEqual({ Person: { size: "large" } });
  });

  it("a label named __proto__ is stored as its own entry", () => {
    const { box, onStylesChange } = show();
    act(() => box.api!.setStyle("__proto__", { size: "large" }));
    const styles = box.api!.styles;
    expect(Object.getPrototypeOf(styles)).toBe(Object.prototype);
    expect(Object.keys(styles)).toEqual(["__proto__"]);
    expect(JSON.parse(JSON.stringify(lastStyles(onStylesChange)))).toEqual(JSON.parse('{"__proto__":{"size":"large"}}'));
    act(() => box.api!.setStyle("__proto__", { size: "auto" }));
    expect(Object.keys(box.api!.styles)).toEqual([]);
  });

  it("a stored size or caption of the wrong kind is dropped", () => {
    const { box } = show({
      initialStyles: {
        Person: { size: "huge" as never, caption: 5 as never },
        Company: { size: "large", caption: "name" },
      },
    });
    expect(box.api!.styles).toEqual({ Company: { size: "large", caption: "name" } });
  });

  it("a stored shape outside circle, square and diamond, and a size in pixels outside 3 to 24, are dropped", () => {
    const { box } = show({
      initialStyles: {
        Person: { shape: "hexagon" as never, size: 30 },
        Company: { shape: "square", size: 8 },
        City: { shape: "diamond", size: 2 },
        AI: { size: Number.NaN },
      },
    });
    expect(box.api!.styles).toEqual({ Company: { shape: "square", size: 8 }, City: { shape: "diamond" } });
  });

  it("an invalid or clashing stored slot is dropped from the styles", () => {
    const { box, onStylesChange } = show({
      initialStyles: {
        Person: { slot: 12, size: "small" },
        Topic: { slot: 3 },
        City: { slot: 3 },
      },
    });
    expect(box.api!.styles).toEqual({ Person: { size: "small" }, Topic: { slot: "other" }, City: { slot: 3 } });
    expect(box.api!.registry.slot("City")).toBe(3);
    expect(colourOf(schemaSwatch("Person"))).toBe("var(--gu-data-1)");
    expect(onStylesChange).not.toHaveBeenCalled();
  });

  it("a scroll closes the popover", () => {
    show();
    open();
    fireEvent.scroll(window);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("a resize of the window places the popover against the swatch where it is now", async () => {
    show();
    const swatch = schemaSwatch("Person");
    const row = swatch.closest("li")!;
    const place = (top: number) => {
      vi.spyOn(swatch, "getBoundingClientRect").mockReturnValue(new DOMRect(20, top, 16, 16));
      vi.spyOn(row, "getBoundingClientRect").mockReturnValue(new DOMRect(10, top - 4, 200, 24));
    };
    place(100);
    const dialog = open();
    await waitFor(() => expect(dialog.style.top).toBe("90px"));
    place(400);
    fireEvent(window, new Event("resize"));
    await waitFor(() => expect(dialog.style.top).toBe("390px"));
  });

  // Shift+Tab from the first radio back to the swatch needs layout to find the tab stops: tests/e2e/parts.spec.ts
  it("focus leaving the popover closes it", async () => {
    show();
    const dialog = open();
    await waitFor(() => expect(within(dialog).getByRole("radio", { name: "Colour 1" })).toHaveFocus());
    // The popover follows focus itself (focusin on the page), so focus really moves
    act(() => schemaSwatch("Company").focus());
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(schemaSwatch("Company")).toHaveFocus();
  });

  it("Reset restores the automatic style", () => {
    const { onStylesChange } = show();
    const dialog = open();
    fireEvent.click(within(dialog).getByRole("radio", { name: "Colour 3" }));
    fireEvent.click(within(dialog).getByRole("radio", { name: "Large" }));
    expect(lastStyles(onStylesChange)).toEqual({ Person: { slot: 2, size: "large" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Reset" }));
    expect(lastStyles(onStylesChange)).toEqual({});
    expect(colourOf(schemaSwatch("Person"))).toBe("var(--gu-data-1)");
    expect(within(dialog).getByRole("radio", { name: "Automatic" })).toHaveAttribute("aria-checked", "true");
  });

  it("the colour choices are exactly 8 slots plus Other", () => {
    show();
    const dialog = open();
    const group = within(dialog).getByRole("radiogroup", { name: "Colour" });
    expect(
      within(group)
        .getAllByRole("radio")
        .map((r) => r.getAttribute("aria-label")),
    ).toEqual(["Colour 1", "Colour 2", "Colour 3", "Colour 4", "Colour 5", "Colour 6", "Colour 7", "Colour 8", "Other"]);
    expect(dialog.querySelectorAll("input")).toHaveLength(0);
    expect(within(dialog).queryByRole("textbox")).toBeNull();
  });

  it("the caption lists the label's property keys and applies at once", () => {
    const { onStylesChange } = show({ result: RESULT });
    const dialog = open();
    const caption = within(dialog).getByRole("combobox", { name: "Caption" });
    expect(
      within(caption)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["Automatic", "age", "email", "name"]);
    fireEvent.change(caption, { target: { value: "email" } });
    expect(lastStyles(onStylesChange)).toEqual({ Person: { caption: "email" } });
    fireEvent.change(caption, { target: { value: "" } });
    expect(lastStyles(onStylesChange)).toEqual({});
  });

  it("initialStyles are applied on mount", () => {
    const { onStylesChange } = show({ initialStyles: { Person: { slot: 4, size: "small" } } });
    expect(colourOf(schemaSwatch("Person"))).toBe("var(--gu-data-5)");
    // The other labels take their slots around it
    expect(colourOf(schemaSwatch("Company"))).toBe("var(--gu-data-1)");
    const dialog = open();
    expect(within(dialog).getByRole("radio", { name: "Colour 5" })).toHaveAttribute("aria-checked", "true");
    expect(within(dialog).getByRole("radio", { name: "Small" })).toHaveAttribute("aria-checked", "true");
    // Giving the styles back is not a change
    expect(onStylesChange).not.toHaveBeenCalled();
  });

  it("a swatch follows a style change made elsewhere", () => {
    const box: { api?: ReturnType<typeof useCategories> } = {};
    function Probe() {
      const api = useCategories();
      useEffect(() => {
        box.api = api;
      });
      return null;
    }
    render(
      <ThemeProvider>
        <CategoryProvider>
          <Probe />
          <Labels />
        </CategoryProvider>
      </ThemeProvider>,
    );
    act(() => box.api!.setStyle("Company", { slot: 6 }));
    expect(colourOf(schemaSwatch("Company"))).toBe("var(--gu-data-7)");
    expect(box.api!.styles).toEqual({ Company: { slot: 6 } });
  });
});

describe("Other in the legend", () => {
  it("is a row like the others, but its swatch is not a control", () => {
    render(
      <ThemeProvider>
        <CategoryProvider>
          <Legend
            entries={[
              { category: "Person", name: "Person", count: 5, slot: 0 },
              { category: null, name: "Other", count: 2, slot: null },
            ]}
          />
        </CategoryProvider>
      </ThemeProvider>,
    );
    const legend = screen.getByRole("list", { name: "Legend" });
    expect(within(legend).getAllByRole("listitem")).toHaveLength(2);
    expect(
      within(legend)
        .getAllByRole("button")
        .map((b) => b.getAttribute("aria-label")),
    ).toEqual(["Change style of Person"]);
  });
});

describe("Other's swatch", () => {
  it("takes the palette's Other colour of the theme, as its nodes do", () => {
    for (const [theme, palette] of [
      ["dark", DARK],
      ["light", LIGHT],
    ] as const) {
      const { container, unmount } = render(
        <ThemeProvider defaultTheme={theme}>
          <CategoryProvider>
            <LabelSwatch category={null} />
          </CategoryProvider>
        </ThemeProvider>,
      );
      expect((container.querySelector(".gu-legend-swatch") as HTMLElement).style.getPropertyValue("--gu-swatch")).toBe(palette.other);
      unmount();
    }
  });
});
