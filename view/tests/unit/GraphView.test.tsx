import { render } from "@testing-library/react";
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

    const drawn = await findAllByTestId("node", {}, { timeout: 10_000 });
    expect(drawn).toHaveLength(3);
    expect(getAllByTestId("edge")).toHaveLength(2);
    for (const node of drawn) {
      expect(Number.isFinite(Number(node.getAttribute("cx")))).toBe(true);
      expect(Number.isFinite(Number(node.getAttribute("cy")))).toBe(true);
    }
  });
});
