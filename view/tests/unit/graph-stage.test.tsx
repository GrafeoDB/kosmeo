import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect, useState, type ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { GraphView3DProps, GraphViewProps } from "../../src/index.js";
import type { Dimension } from "../../src/graph/DimensionSwitch.js";
import type { EdgeInput, NodeInput } from "../../src/graph/data.js";
import { locationOf } from "../../src/location/point.js";
import { peopleInCities } from "../fixtures/cities.js";
import { research } from "../fixtures/research.js";

// The 2D view's onSelectMany as the stage hands it down
const seen = vi.hoisted(() => ({
  onSelectMany: undefined as ((ids: string[], by: "box" | "click", edges: (string | [string, string])[]) => void) | undefined,
}));

// What the stub's kosmeo hides with "auto": a type, or nothing worth hiding
const auto = vi.hoisted(() => ({ hides: { kind: "node", type: "Lab" } as { kind: "node" | "edge"; type: string } | null }));

// Both views as the stage sees them: they report what kosmeo hid, once per choice
const stub = vi.hoisted(
  () =>
    (testId: string) =>
    ({
      layout,
      hide,
      tools,
      onHideResult,
      placeholder,
      positionOf,
      onSelectMany,
    }: Pick<GraphViewProps & GraphView3DProps, "layout" | "hide" | "tools" | "onHideResult" | "positionOf" | "onSelectMany"> & { placeholder?: ReactNode }) => {
      seen.onSelectMany = onSelectMany;
      useEffect(() => {
        const of = (kind: "node" | "edge", types: string | string[] = []) => [types].flat().map((type) => ({ kind, type }));
        const types = hide === "auto" ? (auto.hides ? [auto.hides] : []) : hide ? [...of("node", hide.node), ...of("edge", hide.edge)] : null;
        if (types) onHideResult?.({ hidden: types[0] ?? null, hiddenTypes: types });
        // The real views report once per layout, not per render
        // eslint-disable-next-line react-hooks/exhaustive-deps
      }, [hide]);
      return (
        <div data-testid={testId} data-layout={layout} data-hide={JSON.stringify(hide)} data-mapped={positionOf !== undefined}>
          {tools}
          {placeholder}
        </div>
      );
    },
);

vi.mock("../../src/graph/GraphView.js", async (original) => ({
  ...(await original<typeof import("../../src/graph/GraphView.js")>()),
  GraphView: stub("view"),
}));
vi.mock("../../src/graph3d/GraphView3D.js", () => ({ GraphView3D: stub("view3d") }));

const { GraphStage } = await import("../../src/graph/GraphStage.js");

function Stage({ layout = "tree", start = "2d" as Dimension }) {
  const [dimension, setDimension] = useState<Dimension>(start);
  return <GraphStage nodes={research.nodes} edges={research.edges} layout={layout} dimension={dimension} onDimensionChange={setDimension} />;
}

afterEach(() => {
  cleanup();
  auto.hides = { kind: "node", type: "Lab" };
});

const to = (d: string) => userEvent.click(screen.getByRole("radio", { name: d }));

describe("GraphStage", () => {
  it("keeps the layout across a switch, under its 2D name in every view", async () => {
    render(<Stage />);
    expect(screen.getByRole("radiogroup", { name: "Dimension" })).toBeTruthy();
    expect(screen.getByTestId("view").dataset.layout).toBe("tree");
    await to("3D");
    expect(screen.queryByTestId("view")).toBeNull();
    expect(screen.getByTestId("view3d").dataset.layout).toBe("tree");
    await to("2D");
    expect(screen.getByTestId("view").dataset.layout).toBe("tree");
  });

  it("reads a 3D name as its 2D layout", () => {
    render(<Stage layout="cone" start="3d" />);
    expect(screen.getByTestId("view3d").dataset.layout).toBe("tree");
  });

  it("hides nothing in 2D and has no hide control there; 2.5D starts from auto, 3D from off", async () => {
    render(<Stage />);
    expect(screen.getByTestId("view").dataset.hide).toBe("null");
    expect(screen.queryByRole("button", { name: /^Hide/ })).toBeNull();
    await to("2.5D");
    expect(screen.getByTestId("view").dataset.hide).toBe('"auto"');
    expect(screen.getByRole("button", { name: "Hide: auto, Lab" })).toBeTruthy();
    await to("3D");
    expect(screen.getByTestId("view3d").dataset.hide).toBe("null");
    expect(screen.getByRole("button", { name: "Hide: off" })).not.toHaveAttribute("aria-disabled");
  });

  it("hides a type in 3D from the same menu, and says what auto hid there", async () => {
    render(<Stage start="3d" />);
    await userEvent.click(screen.getByRole("button", { name: "Hide: off" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: /^auto/ }));
    expect(screen.getByTestId("view3d").dataset.hide).toBe('"auto"');
    expect(screen.getByRole("button", { name: "Hide: auto, Lab" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: /^Hide:/ }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "MEMBER_OF" }));
    expect(screen.getByTestId("view3d").dataset.hide).toBe('{"edge":"MEMBER_OF"}');
    // 2.5D keeps its own pick
    await to("2.5D");
    expect(screen.getByTestId("view").dataset.hide).toBe('"auto"');
  });

  it("keeps each dimension's own pick across a round trip", async () => {
    render(<Stage start="2.5d" />);
    await userEvent.click(screen.getByRole("button", { name: /^Hide:/ }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "MEMBER_OF" }));
    expect(screen.getByTestId("view").dataset.hide).toBe('{"edge":"MEMBER_OF"}');
    await to("2D");
    expect(screen.getByTestId("view").dataset.hide).toBe("null");
    await to("3D");
    await to("2.5D");
    expect(screen.getByTestId("view").dataset.hide).toBe('{"edge":"MEMBER_OF"}');
  });

  it("names the first of several hidden types on the hide control, and how many more", () => {
    const { rerender } = render(<GraphStage nodes={research.nodes} edges={research.edges} dimension="2.5d" hide={{ node: ["Lab", "Paper"], edge: "CITES" }} />);
    expect(screen.getByRole("button", { name: "Hide: Lab and 2 more" })).toBeInTheDocument();
    rerender(<GraphStage nodes={research.nodes} edges={research.edges} dimension="2.5d" hide={{ node: ["Lab"] }} />);
    expect(screen.getByRole("button", { name: "Hide: Lab" })).toBeInTheDocument();
  });

  it("says when auto finds nothing worth hiding, on the hide control and on the 2.5D setting", async () => {
    auto.hides = null;
    render(<Stage start="2.5d" />);
    expect(screen.getByRole("button", { name: "Hide: nothing worth hiding" })).toBeTruthy();
    expect(screen.getByRole("radio", { name: "2.5D" })).toHaveAccessibleDescription("Nothing worth hiding: drawn as 2D");
  });

  it("says when auto finds nothing worth hiding in 3D, on the hide control only", async () => {
    auto.hides = null;
    render(<Stage start="3d" />);
    await userEvent.click(screen.getByRole("button", { name: "Hide: off" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: /^auto/ }));
    expect(screen.getByRole("button", { name: "Hide: nothing worth hiding" })).toBeTruthy();
    expect(screen.getByRole("radio", { name: "2.5D" })).toHaveAccessibleDescription("A type on a lower layer, drawn faint");
  });

  it("forgets what auto hid when the graph changes, also by its edges alone", async () => {
    const { GraphStage: ViewStage } = await import("../../src/graph/GraphStage.js");
    const view = render(<ViewStage nodes={research.nodes} edges={research.edges} dimension="2.5d" />);
    expect(screen.getByRole("button", { name: "Hide: auto, Lab" })).toBeTruthy();
    // The same nodes with new edges are a new graph, which the stub's view hasn't reported on
    view.rerender(<ViewStage nodes={research.nodes} edges={research.edges.slice()} dimension="2.5d" />);
    expect(screen.getByRole("button", { name: "Hide: auto" })).toBeTruthy();
  });

  it("gives positionOf to the view of every dimension", () => {
    const positionOf = () => null;
    const { rerender } = render(<GraphStage nodes={research.nodes} edges={research.edges} positionOf={positionOf} />);
    expect(screen.getByTestId("view")).toHaveAttribute("data-mapped", "true");

    rerender(<GraphStage nodes={research.nodes} edges={research.edges} positionOf={positionOf} dimension="3d" />);
    expect(screen.getByTestId("view3d")).toHaveAttribute("data-mapped", "true");
  });

  it("hands the 2D view's multi-selection on with its relationships", () => {
    const onSelectMany = vi.fn();
    render(<GraphStage nodes={research.nodes} edges={research.edges} view={{ onSelectMany }} />);
    act(() => seen.onSelectMany!(["p01", "p02"], "box", ["e0", ["p01", "p02"]]));
    expect(onSelectMany).toHaveBeenCalledWith(["p01", "p02"], "box", ["e0", ["p01", "p02"]]);
  });

  it("draws no switch without onDimensionChange", () => {
    render(<GraphStage nodes={research.nodes} edges={research.edges} dimension="2.5d" />);
    expect(screen.queryByRole("radiogroup")).toBeNull();
    expect(screen.getByRole("button", { name: /^Hide:/ })).toBeTruthy();
  });
});

describe("GraphStage with located nodes", () => {
  const people = peopleInCities();
  const stage = (dimension: Dimension, graph: { nodes: NodeInput[]; edges: EdgeInput[] } = people) => (
    <GraphStage nodes={graph.nodes} edges={graph.edges} positionOf={locationOf} dimension={dimension} onDimensionChange={() => {}} />
  );

  it("offers 2D and 3D, without 2.5D, while located nodes are drawn", () => {
    render(stage("2d"));
    expect(screen.getAllByRole("radio").map((radio) => radio.textContent)).toEqual(["2D", "3D"]);
  });

  it("has no hide menu while located nodes are drawn, in 3D either", () => {
    render(stage("3d"));
    expect(screen.queryByRole("button", { name: /^Hide/ })).toBeNull();
  });

  it("shows an app's 2.5D as 2D over located nodes, and 2.5D with its hide menu again for a graph with none", () => {
    const view = render(stage("2.5d"));
    expect(screen.getByRole("radio", { name: "2D" })).toBeChecked();
    expect(screen.queryByRole("button", { name: /^Hide/ })).toBeNull();

    view.rerender(stage("2.5d", research));
    expect(screen.getByRole("radio", { name: "2.5D" })).toBeChecked();
    expect(screen.getByRole("button", { name: /^Hide/ })).toBeTruthy();
  });
});
