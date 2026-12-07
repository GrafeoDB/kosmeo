import { render } from "@testing-library/react";
import init, { Options, runLayout } from "kosmeo";
import { describe, expect, it } from "vitest";
import { GraphView } from "../../src/index.ts";

describe("GraphView", () => {
  it("draws every node and edge at the positions kosmeo returns", async () => {
    const nodes = [{ id: "a" }, { id: "b" }, { id: "c" }];
    const edges = [
      { source: "a", target: "b" },
      { source: "b", target: "c" },
    ];
    const { findAllByTestId, getAllByTestId } = render(<GraphView nodes={nodes} edges={edges} seed={7} />);

    // The same run as the view's: classic, seed 7; y flipped for SVG
    await init();
    const options = new Options();
    options.preset = "classic";
    options.seed = 7;
    const result = await runLayout(3, new Uint32Array([0, 1, 1, 2]), options, { frames: false });
    const want = Array.from({ length: 3 }, (_, i) => [result.positions[2 * i], -result.positions[2 * i + 1]]);
    result.free();
    options.free();

    const drawn = await findAllByTestId("node", {}, { timeout: 10_000 });
    expect(drawn.map((node) => [Number(node.getAttribute("cx")), Number(node.getAttribute("cy"))])).toEqual(want);
    const lines = getAllByTestId("edge").map((line) => ["x1", "y1", "x2", "y2"].map((name) => Number(line.getAttribute(name))));
    expect(lines).toEqual([
      [...want[0], ...want[1]],
      [...want[1], ...want[2]],
    ]);
  });

  it("draws an empty graph as an empty SVG", async () => {
    const { container } = render(<GraphView nodes={[]} edges={[]} />);
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(container.querySelector("svg")?.getAttribute("viewBox")).toBeNull();
  });
});
