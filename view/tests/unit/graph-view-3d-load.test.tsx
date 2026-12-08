import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CategoryProvider, GraphView3D, ThemeProvider, VIEW_NOTES, type GraphData } from "../../src/index.js";

// The renderer's chunk does not arrive (offline, or replaced by a new deploy)
vi.mock("../../src/graph3d/scene3d.js", () => {
  throw new Error("Failed to fetch dynamically imported module");
});

afterEach(cleanup);

const result: GraphData = {
  nodes: [{ id: "a", labels: ["Person"], properties: { name: "Richard" } }],
  edges: [],
};

describe("GraphView3D without its chunk", () => {
  it("says the 3D view did not load, not that WebGL is off", async () => {
    render(
      <ThemeProvider>
        <CategoryProvider>
          <GraphView3D nodes={result.nodes} edges={result.edges} />
        </CategoryProvider>
      </ThemeProvider>,
    );
    expect(await screen.findByText(VIEW_NOTES.load3dFailed)).toBeInTheDocument();
    expect(screen.queryByText(VIEW_NOTES.noWebgl)).toBeNull();
  });
});
