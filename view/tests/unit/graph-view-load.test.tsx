import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CategoryProvider, GraphView, ThemeProvider, VIEW_NOTES, type GraphData } from "../../src/index.js";

// The renderer's chunk does not arrive. Vitest rejects the import with an error of its own (the factory's as its cause);
// a browser's says "Failed to fetch dynamically imported module"
vi.mock("../../src/graph/renderer.js", () => {
  throw new TypeError("Failed to fetch dynamically imported module");
});

// A browser with WebGL 2, so a failed import is the chunk's, not WebGL's (jsdom has none)
beforeEach(() => vi.stubGlobal("WebGL2RenderingContext", class {}));
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const result = (name: string): GraphData => ({
  nodes: [{ id: "a", labels: ["Person"], properties: { name } }],
  edges: [],
});

const ui = (r: GraphData) => (
  <ThemeProvider>
    <CategoryProvider>
      <GraphView nodes={r.nodes} edges={r.edges} layout="circular" />
    </CategoryProvider>
  </ThemeProvider>
);

describe("GraphView without its renderer chunk", () => {
  it("says the view did not load, with why (not that WebGL is off), and the results after it add no layer to the stage", async () => {
    const { rerender } = render(ui(result("Richard")));
    const note = await screen.findByText((text) => text.startsWith(VIEW_NOTES.loadFailed));
    // The import's error message, after the note
    expect(note.textContent!.slice(VIEW_NOTES.loadFailed.length)).toMatch(/^ \(.+\)$/);
    expect(screen.queryByText(VIEW_NOTES.noWebgl)).toBeNull();
    for (const name of ["Gavin", "Monica", "Jared"]) {
      rerender(ui(result(name)));
      await act(() => new Promise((done) => setTimeout(done, 20)));
    }
    expect(screen.getByText((text) => text.startsWith(VIEW_NOTES.loadFailed))).toBeInTheDocument();
    expect(document.querySelectorAll(".gu-graph-layer")).toHaveLength(0);
  });
});

describe("GraphView in a browser without WebGL 2", () => {
  it("says WebGL is off when the renderer's import failed for want of WebGL2RenderingContext", async () => {
    vi.stubGlobal("WebGL2RenderingContext", undefined);
    render(ui(result("Richard")));
    expect(await screen.findByText(VIEW_NOTES.noWebgl)).toBeInTheDocument();
    expect(screen.queryByText((text) => text.startsWith(VIEW_NOTES.loadFailed))).toBeNull();
  });
});
