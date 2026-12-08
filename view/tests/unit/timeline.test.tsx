import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { GraphShown } from "../../src/graph/shown.js";
import { Timeline, type TimelineProps } from "../../src/timeline/Timeline.js";

// Years 2016 to 2021 (year bins); u has no date, `weight` is a number auto never reads as one
const nodes = [
  { id: "a", properties: { published: "2016-05-01", weight: 3 } },
  { id: "b", properties: { published: "2017-01-01", weight: 1 } },
  { id: "c", properties: { published: "2020-12-31T23:59:59Z", weight: 2 } },
  { id: "d", properties: { published: "2021-01-01", weight: 5 } },
  { id: "u", properties: { weight: 4 } },
];
const edges = [
  { id: "ab", source: "a", target: "b", properties: { published: "2016-06-01" } },
  { id: "bu", source: "b", target: "u", properties: {} },
];
const year = (y: number) => Date.UTC(y, 0, 1);

function shownOf(props: Partial<TimelineProps>) {
  const onShownChange = vi.fn<(shown: GraphShown | null) => void>();
  const view = render(<Timeline nodes={nodes} edges={edges} onShownChange={onShownChange} {...props} />);
  const last = () => {
    const shown = onShownChange.mock.lastCall![0]!;
    return { nodes: [...(shown.nodes as Set<string>)].sort(), edges: [...(shown.edges as Set<string>)].sort() };
  };
  return { view, last, onShownChange };
}

afterEach(cleanup);

describe("the timeline", () => {
  it("shows everything dated, and the undated, before a range is set; auto reads published, not the number", () => {
    const onPropertyChange = vi.fn();
    const { last } = shownOf({ onPropertyChange });
    expect(onPropertyChange).toHaveBeenLastCalledWith("published");
    expect(last()).toEqual({ nodes: ["a", "b", "c", "d", "u"], edges: ["ab", "bu"] });
    expect(screen.getByRole("status").textContent).toBe("5 of 5 nodes");
  });

  it("takes a range from its first time up to, not including, its last: the last day of 2020 in, 2021's first out", () => {
    const { last } = shownOf({ defaultRange: [year(2017), year(2021)] });
    expect(last().nodes).toEqual(["b", "c", "u"]);
    expect(screen.getByText("2017 to 2020")).toBeTruthy();
  });

  it("keeps undated items in by default and hides them on request; an undated edge goes with them", () => {
    expect(shownOf({ defaultRange: [year(2016), year(2018)] }).last()).toEqual({ nodes: ["a", "b", "u"], edges: ["ab", "bu"] });
    const hidden = shownOf({ defaultRange: [year(2016), year(2018)], undated: "hide" }).last();
    expect(hidden).toEqual({ nodes: ["a", "b"], edges: ["ab"] });
  });

  it("in cumulative mode shows from the first bin up to the handle, whatever the range's start", () => {
    const { last } = shownOf({ mode: "cumulative", defaultRange: [year(2019), year(2021)] });
    expect(last().nodes).toEqual(["a", "b", "c", "u"]);
    expect(screen.getAllByRole("slider")).toHaveLength(1);
  });

  it("in window mode has two handles that say their dates", () => {
    shownOf({ defaultRange: [year(2017), year(2019)] });
    const handles = screen.getAllByRole("slider");
    expect(handles.map((h) => h.getAttribute("aria-valuetext"))).toEqual(["2017", "2018"]);
  });

  it("moves the focused handle with the arrows, up to the other one, and the whole range with Shift", async () => {
    const user = userEvent.setup();
    shownOf({ defaultRange: [year(2017), year(2019)] });
    const [from, to] = screen.getAllByRole("slider");
    const said = () => [from, to].map((h) => h.getAttribute("aria-valuetext"));
    from.focus();
    await user.keyboard("{ArrowRight}");
    expect(said()).toEqual(["2018", "2018"]);
    await user.keyboard("{ArrowRight}");
    expect(said()).toEqual(["2018", "2018"]);
    await user.keyboard("{Shift>}{ArrowRight}{/Shift}");
    expect(said()).toEqual(["2019", "2019"]);
    to.focus();
    await user.keyboard("{End}");
    expect(said()).toEqual(["2019", "2021"]);
    await user.keyboard("{Shift>}{ArrowLeft}{/Shift}");
    expect(said()).toEqual(["2018", "2020"]);
  });

  it("plays a range over every bin by growing it from the first, and slides a narrower one", () => {
    vi.useFakeTimers();
    try {
      shownOf({});
      const range = () => document.querySelector(".gu-timeline-range")!.textContent;
      fireEvent.click(screen.getByRole("button", { name: "Play" }));
      expect(range()).toBe("2016");
      act(() => void vi.advanceTimersByTime(700));
      expect(range()).toBe("2016 to 2017");
      for (let i = 0; i < 6; i++) act(() => void vi.advanceTimersByTime(700));
      expect(range()).toBe("2016 to 2021");
      expect(screen.getByRole("button", { name: "Play" })).toHaveAttribute("aria-pressed", "false");
      cleanup();
      shownOf({ defaultRange: [year(2017), year(2019)] });
      fireEvent.click(screen.getByRole("button", { name: "Play" }));
      act(() => void vi.advanceTimersByTime(700));
      expect(range()).toBe("2018 to 2019");
    } finally {
      vi.useRealTimers();
    }
  });

  it("follows a controlled range", () => {
    const { view, last } = shownOf({ range: [year(2016), year(2017)] });
    expect(last().nodes).toEqual(["a", "u"]);
    view.rerender(<Timeline nodes={nodes} edges={edges} range={[year(2021), year(2022)]} onShownChange={() => {}} />);
    expect(document.querySelector(".gu-timeline-range")!.textContent).toBe("2021");
  });

  it("reads a named numeric property as epoch milliseconds, and timeOf over any property", () => {
    const onPropertyChange = vi.fn();
    const numbers = shownOf({ property: "weight", onPropertyChange }).last();
    expect(onPropertyChange).toHaveBeenLastCalledWith("weight");
    expect(numbers.nodes).toEqual(["a", "b", "c", "d", "u"]);
    const timeOf = (item: { id: string }) => (item.id === "a" ? year(2000) : null);
    const own = shownOf({ timeOf, undated: "hide" });
    expect(own.last().nodes).toEqual(["a"]);
  });

  it("says when nothing is dated, and passes no filter", () => {
    const { onShownChange } = shownOf({ property: "missing" });
    expect(onShownChange).toHaveBeenLastCalledWith(null);
    expect(screen.getByText("Nothing here is dated.")).toBeTruthy();
  });
});
