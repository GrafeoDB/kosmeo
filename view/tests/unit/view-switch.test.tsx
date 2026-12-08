import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ViewSwitch } from "../../src/index.js";

afterEach(cleanup);

describe("ViewSwitch with the 3D view", () => {
  it("shows only the given views, the 3D one named 3D", () => {
    const onChange = vi.fn();
    render(<ViewSwitch value="graph" onChange={onChange} views={["graph", "3d", "table"]} />);
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual(["Graph", "3D", "Table"]);
    const three = screen.getByRole("radio", { name: "3D" });
    expect(three).toHaveAttribute("aria-checked", "false");
    fireEvent.click(three);
    expect(onChange).toHaveBeenCalledWith("3d");
    // The arrow keys move through the given views only; each key's own call, not the click's
    onChange.mockClear();
    fireEvent.keyDown(screen.getByRole("radio", { name: "Graph" }), { key: "ArrowRight" });
    expect(onChange.mock.calls).toEqual([["3d"]]);
    fireEvent.keyDown(screen.getByRole("radio", { name: "Graph" }), { key: "End" });
    expect(onChange.mock.calls).toEqual([["3d"], ["table"]]);
  });

  it("a stage that narrows later brings the chosen view back into view", () => {
    let resized: () => void = () => {};
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(report: () => void) {
          resized = report;
        }
        observe() {}
        disconnect() {}
      },
    );
    // The switch 100px wide; its buttons 60px each, side by side
    const rect = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      if (this.classList.contains("gu-view-switch-track")) return new DOMRect(0, 0, 100, 28);
      const index = [...(this.parentElement?.children ?? [])].indexOf(this);
      const left = index * 60 - (this.parentElement?.scrollLeft ?? 0);
      return new DOMRect(left, 0, 60, 28);
    });
    try {
      render(<ViewSwitch value="plan" onChange={() => {}} />);
      const group = screen.getByRole("radiogroup", { name: "View" }).querySelector<HTMLElement>(".gu-view-switch-track")!;
      // Plan (180 to 240) is shown at first
      expect(group.scrollLeft).toBe(140);
      group.scrollLeft = 0;
      resized();
      expect(group.scrollLeft).toBe(140);
    } finally {
      rect.mockRestore();
      vi.unstubAllGlobals();
    }
  });

  it("without views offers the four it always did, no 3D", () => {
    render(<ViewSwitch value="graph" onChange={() => {}} />);
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual(["Graph", "Table", "JSON", "Plan"]);
    expect(screen.queryByRole("radio", { name: "3D" })).toBeNull();
  });
});
