import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CategoryProvider, GraphView3D, ThemeProvider, VIEW_NOTES, type GraphData, type GraphView3DProps } from "../../src/index.js";

afterEach(cleanup);

const graphResult: GraphData = {
  nodes: [
    { id: "a", labels: ["Person"], properties: { name: "Richard" } },
    { id: "b", labels: ["Company"], properties: { name: "Pied Piper" } },
  ],
  edges: [{ id: "e", type: "WORKS_AT", source: "a", target: "b", properties: {} }],
};

function view(props: GraphView3DProps) {
  return render(
    <ThemeProvider>
      <CategoryProvider>
        <GraphView3D {...props} />
      </CategoryProvider>
    </ThemeProvider>,
  );
}

describe("GraphView3D", () => {
  it("shows the empty note with no result", () => {
    view({});
    expect(screen.getByRole("status")).toHaveTextContent(VIEW_NOTES.empty);
    expect(screen.queryByRole("region", { name: "3D graph" })).toBeNull();
  });

  it("says no nodes is no graph", () => {
    view({ nodes: [], edges: [] });
    expect(screen.getByRole("status")).toHaveTextContent(VIEW_NOTES.noGraph);
    expect(screen.queryByRole("region", { name: "3D graph" })).toBeNull();
  });

  it("falls back to the no-WebGL note without WebGL, and nothing throws", async () => {
    // jsdom has no WebGL: the renderer cannot start
    const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      expect(() => view({ ...graphResult })).not.toThrow();
      expect(await screen.findByText(VIEW_NOTES.noWebgl)).toBeInTheDocument();
      expect(screen.getByRole("status")).toHaveTextContent(VIEW_NOTES.noWebgl);
      expect(document.querySelector("canvas")).toBeNull();
      expect(screen.queryByRole("button", { name: "Fit" })).toBeNull();
    } finally {
      quiet.mockRestore();
    }
  });

  it("says when its container gives it no height, once, and drops the note when a height comes", async () => {
    const observers: (() => void)[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(report: () => void) {
          observers.push(report);
        }
        observe() {}
        disconnect() {}
      },
    );
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
    // jsdom lays nothing out: the stage is shown, as wide as its container and 0 high, until the test gives it a height
    const size = { width: 800, height: 0 };
    const stage = (el: Element) => el.classList.contains("gu-graph3d-stage");
    Object.defineProperty(HTMLElement.prototype, "checkVisibility", { configurable: true, value: () => true });
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get() {
        return stage(this) ? size.width : 0;
      },
    });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", {
      configurable: true,
      get() {
        return stage(this) ? size.height : 0;
      },
    });
    try {
      view({ ...graphResult });
      expect(await screen.findByText(VIEW_NOTES.noSize)).toBeInTheDocument();
      expect(document.querySelector(".gu-graph3d")).toHaveAttribute("data-flat", "true");
      expect(warn).toHaveBeenCalledTimes(1);
      size.height = 600;
      act(() => observers.forEach((report) => report()));
      await waitFor(() => expect(screen.queryByText(VIEW_NOTES.noSize)).toBeNull());
      expect(document.querySelector(".gu-graph3d")).not.toHaveAttribute("data-flat");
    } finally {
      for (const key of ["checkVisibility", "clientWidth", "clientHeight"]) delete (HTMLElement.prototype as unknown as Record<string, unknown>)[key];
      vi.unstubAllGlobals();
      warn.mockRestore();
      quiet.mockRestore();
    }
  });

  it.each([
    ["with checkVisibility", true],
    ["without checkVisibility, by its client rects", false],
  ])("says so too when a hidden view shows later with no height (%s)", async (_name, native) => {
    const observers: (() => void)[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(report: () => void) {
          observers.push(report);
        }
        observe() {}
        disconnect() {}
      },
    );
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
    // Mounted in a hidden tab: not shown and 0 wide, until the test shows it, still 0 high
    const state = { shown: false, width: 0 };
    const stage = (el: Element) => el.classList.contains("gu-graph3d-stage");
    if (native) Object.defineProperty(HTMLElement.prototype, "checkVisibility", { configurable: true, value: () => state.shown });
    Object.defineProperty(HTMLElement.prototype, "getClientRects", {
      configurable: true,
      value() {
        return state.shown ? [{}] : [];
      },
    });
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get() {
        return stage(this) ? state.width : 0;
      },
    });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 0 });
    try {
      view({ ...graphResult });
      await act(async () => {});
      expect(screen.queryByText(VIEW_NOTES.noSize)).toBeNull();
      expect(warn).not.toHaveBeenCalled();
      Object.assign(state, { shown: true, width: 800 });
      act(() => observers.forEach((report) => report()));
      expect(await screen.findByText(VIEW_NOTES.noSize)).toBeInTheDocument();
      expect(warn).toHaveBeenCalledTimes(1);
    } finally {
      for (const key of ["checkVisibility", "getClientRects", "clientWidth", "clientHeight"])
        delete (HTMLElement.prototype as unknown as Record<string, unknown>)[key];
      vi.unstubAllGlobals();
      warn.mockRestore();
      quiet.mockRestore();
    }
  });
});
