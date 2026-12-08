import { cleanup, render, screen } from "@testing-library/react";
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
});
