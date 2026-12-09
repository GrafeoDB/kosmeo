import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { readFileSync } from "node:fs";
import path from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Legend, type LegendEntry } from "../../src/index.js";

afterEach(cleanup);

const entries: LegendEntry[] = [
  { category: "Person", name: "Person", count: 5, slot: 0 },
  { category: null, name: "Other", count: 2, slot: null },
];

/** A legend that keeps its own hidden list, as an app would. */
function Stateful({ onToggle }: { onToggle: (c: string | null) => void }) {
  const [hidden, setHidden] = useState<(string | null)[]>([]);
  return (
    <Legend
      entries={entries}
      hidden={hidden}
      onToggleHidden={(c) => {
        onToggle(c);
        setHidden((h) => (h.includes(c) ? h.filter((x) => x !== c) : [...h, c]));
      }}
    />
  );
}

describe("Legend hide toggles", () => {
  it("has no controls of its own without the props", () => {
    render(<Legend entries={entries} />);
    expect(screen.queryByRole("button", { name: /^(Hide|Show) / })).toBeNull();
    expect(screen.queryByRole("button", { name: "Legend" })).toBeNull();
  });

  it("a click calls onToggleHidden and flips aria-pressed; the name stays Hide, so it never contradicts the state", async () => {
    const onToggle = vi.fn();
    render(<Stateful onToggle={onToggle} />);
    const hide = screen.getByRole("button", { name: "Hide Person" });
    expect(hide).toHaveAttribute("aria-pressed", "false");
    await userEvent.click(hide);
    expect(onToggle).toHaveBeenCalledWith("Person");
    expect(screen.getByRole("button", { name: "Hide Person" })).toBe(hide);
    expect(hide).toHaveAttribute("aria-pressed", "true");
    expect(screen.queryByRole("button", { name: /^Show / })).toBeNull();
  });

  it.each([["{Enter}"], [" "]])("the key %j toggles", async (key) => {
    const onToggle = vi.fn();
    render(<Stateful onToggle={onToggle} />);
    screen.getByRole("button", { name: "Hide Person" }).focus();
    await userEvent.keyboard(key);
    expect(onToggle).toHaveBeenCalledTimes(1);
    expect(onToggle).toHaveBeenCalledWith("Person");
  });

  it("Other calls with null", async () => {
    const onToggle = vi.fn();
    render(<Stateful onToggle={onToggle} />);
    await userEvent.click(screen.getByRole("button", { name: "Hide Other" }));
    expect(onToggle).toHaveBeenCalledWith(null);
  });

  it("the swatch still opens nothing new: its control is separate", () => {
    render(<Legend entries={entries} hidden={["Person"]} onToggleHidden={() => {}} />);
    expect(screen.getByRole("button", { name: "Hide Person" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Hide Other" })).toHaveAttribute("aria-pressed", "false");
  });

  it("a hidden entry is marked for styling and the list keeps its items", () => {
    render(<Legend entries={entries} hidden={["Person"]} onToggleHidden={() => {}} />);
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    expect(screen.getAllByRole("listitem")[0]).toHaveAttribute("data-hidden", "true");
  });
});

describe("Legend fold", () => {
  it("folding collapses the list, keeps focus on the trigger and reports", async () => {
    const onFold = vi.fn();
    function Folding() {
      const [folded, setFolded] = useState(false);
      return (
        <Legend
          entries={entries}
          folded={folded}
          onFoldChange={(f) => {
            onFold(f);
            setFolded(f);
          }}
        />
      );
    }
    render(<Folding />);
    const trigger = screen.getByRole("button", { name: "Legend" });
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    await userEvent.click(trigger);
    expect(onFold).toHaveBeenCalledWith(true);
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("listitem")).toBeNull();
    expect(trigger).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(onFold).toHaveBeenLastCalledWith(false);
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    expect(trigger).toHaveFocus();
  });

  it("starts folded when folded is true", () => {
    render(<Legend entries={entries} folded onFoldChange={() => {}} />);
    expect(screen.getByRole("button", { name: "Legend" })).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("listitem")).toBeNull();
  });

  it("defaultFolded adds the header and keeps the fold itself, starting folded or open", async () => {
    const view = render(<Legend entries={entries} defaultFolded />);
    const trigger = screen.getByRole("button", { name: "Legend" });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("listitem")).toBeNull();
    await userEvent.click(trigger);
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    view.unmount();
    render(<Legend entries={entries} defaultFolded={false} />);
    expect(screen.getByRole("button", { name: "Legend" })).toHaveAttribute("aria-expanded", "true");
  });

  it("the fold trigger is at least 24px tall", () => {
    const css = readFileSync(path.join(import.meta.dirname, "../../src/graph/graph.css"), "utf8");
    const at = css.indexOf(".gu-legend-fold {");
    expect(css.slice(at, css.indexOf("}", at))).toMatch(/min-height:\s*24px/);
  });
});

describe("Legend hidden Other", () => {
  it("null in hidden marks the Other entry hidden", () => {
    render(<Legend entries={entries} hidden={[null]} onToggleHidden={() => {}} />);
    expect(screen.getByRole("button", { name: "Hide Other" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Hide Person" })).toHaveAttribute("aria-pressed", "false");
  });
});

describe("Legend counts under a filter", () => {
  it("a category with nodes left out reads what is shown of it; a whole one keeps its count", () => {
    const filtered: LegendEntry[] = [
      { category: "Person", name: "Person", count: 17, shown: 12, slot: 0 },
      { category: "Company", name: "Company", count: 4, slot: 1 },
    ];
    const { container } = render(<Legend entries={filtered} />);
    expect([...container.querySelectorAll(".gu-legend-count")].map((c) => c.textContent)).toEqual(["12 of 17", "4"]);
  });
});
