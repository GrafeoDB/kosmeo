import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { useEffect } from "react";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  AnchoredCard,
  CategoryProvider,
  DerivedRelationshipCard,
  LabelSwatch,
  NodeDetailsCard,
  useCategories,
  NodePopover,
  PropertyList,
  RelationshipCard,
  type GraphNode,
} from "../../src/index.js";
import { pressedGraph, watchPresses } from "../../src/page/press.js";

afterEach(() => {
  cleanup();
  document.querySelectorAll(".gu-graph-focus, [data-opener]").forEach((e) => e.remove());
});

const anchor = { x: 200, y: 120 };

function opener() {
  const button = document.createElement("button");
  button.dataset.opener = "";
  button.textContent = "Open";
  document.body.append(button);
  button.focus();
  return button;
}

function graphCanvas() {
  const canvas = document.createElement("div");
  canvas.className = "gu-graph-focus";
  canvas.tabIndex = 0;
  document.body.append(canvas);
  return canvas;
}

describe("PropertyList", () => {
  it("lists every property as a key and a value, each key titled with its full name", () => {
    render(<PropertyList properties={{ name: "Pied Piper", founded: 2014, tags: ["compression"] }} />);
    const rows = screen.getAllByRole("listitem");
    expect(rows.map((r) => r.textContent)).toEqual(["namePied Piper", "founded2014", "tagscompression"]);
    expect(within(rows[0]).getByText("name")).toHaveAttribute("title", "name");
  });

  it("shows a list as its items, comma separated, and a nested value as JSON", () => {
    render(
      <PropertyList properties={{ authors: ["Jacob Devlin", "Ming-Wei Chang", "Kenton Lee"], mixed: [1, null, [2, 3], { a: 1 }], none: [], meta: { a: 1 } }} />,
    );
    expect(screen.getAllByRole("listitem").map((r) => r.textContent)).toEqual([
      "authorsJacob Devlin, Ming-Wei Chang, Kenton Lee",
      'mixed1, -, [2,3], {"a":1}',
      "none[]",
      'meta{"a":1}',
    ]);
  });

  it("shows a point as its coordinates, also in a list, and a broken one as JSON", () => {
    const amsterdam = { $point: { crs: "wgs-84", longitude: 4.9041, latitude: 52.3676 } };
    const nowhere = { $point: { crs: "wgs-84", longitude: 4.9041, latitude: 152 } };

    render(<PropertyList properties={{ home: amsterdam, seen: [amsterdam, 3], broken: nowhere }} />);

    expect(screen.getAllByRole("listitem").map((r) => r.textContent)).toEqual([
      "home52.3676, 4.9041",
      "seen52.3676, 4.9041, 3",
      'broken{"$point":{"crs":"wgs-84","longitude":4.9041,"latitude":152}}',
    ]);
  });

  it("says when there is nothing to list", () => {
    render(<PropertyList properties={{}} />);
    expect(screen.getByText("No properties.")).toBeInTheDocument();
    expect(screen.queryByRole("list")).toBeNull();
  });

  it("with hideUnderscored, leaves out the keys that start with _", () => {
    const { rerender } = render(<PropertyList properties={{ _schema: true, _schemaLabel: "Person", name: "Person" }} hideUnderscored />);
    expect(screen.getAllByRole("listitem").map((r) => r.textContent)).toEqual(["namePerson"]);
    rerender(<PropertyList properties={{ _schema: true }} hideUnderscored />);
    expect(screen.getByText("No properties.")).toBeInTheDocument();
  });

  it("formatCell renders a value its own way; undefined keeps the built-in text", () => {
    render(<PropertyList properties={{ v: [1, 2, 3], n: 1 }} formatCell={(value) => (Array.isArray(value) ? "vector (3)" : undefined)} />);
    expect(screen.getAllByRole("listitem").map((r) => r.textContent)).toEqual(["vvector (3)", "n1"]);
  });
});

describe("a card's header and categoryOf", () => {
  const bert: GraphNode = { id: "bert", labels: ["Paper"], properties: { name: "BERT", field: "NLP" } };
  const byField = (n: GraphNode) => (typeof n.properties.field === "string" ? n.properties.field : null);
  const chips = (dialog: HTMLElement) => [...dialog.querySelectorAll(".gu-label-chip")];
  const colour = (chip: Element) => (chip.querySelector(".gu-swatch") as HTMLElement | null)?.style.getPropertyValue("--gu-swatch") ?? null;
  const card = (node?: GraphNode) => (
    <NodeDetailsCard name="BERT" labels={bert.labels} node={node} properties={bert.properties} anchor={anchor} sheet={false} onClose={() => {}} />
  );

  it("reads the category first, in its colour, then the labels as plain chips", async () => {
    // A view's categorising gives NLP its colour
    function Assign() {
      const { assignFrom } = useCategories();
      useEffect(() => assignFrom({ nodes: [bert], edges: [] }), [assignFrom]);
      return null;
    }
    render(
      <CategoryProvider categoryOf={byField}>
        <Assign />
        <span data-testid="other">
          <LabelSwatch category={null} />
        </span>
        {card(bert)}
      </CategoryProvider>,
    );
    const other = (screen.getByTestId("other").querySelector(".gu-swatch") as HTMLElement).style.getPropertyValue("--gu-swatch");
    const dialog = await screen.findByRole("dialog", { name: "BERT" });
    await waitFor(() => expect(colour(chips(dialog)[0])).not.toBe(other));
    const [first, second, ...rest] = chips(dialog);
    expect([first.textContent, second.textContent, rest.length]).toEqual(["NLP", "Paper", 0]);
    expect(colour(second)).toBeNull();
  });

  it("NodePopover reads it the same way", async () => {
    render(
      <CategoryProvider categoryOf={byField}>
        <NodePopover node={bert} anchor={anchor} pinned={false} onClose={() => {}} />
      </CategoryProvider>,
    );
    expect(chips(await screen.findByRole("dialog")).map((c) => c.textContent)).toEqual(["NLP", "Paper"]);
  });

  it("is unchanged under the default categoryOf, and without the node", async () => {
    const node: GraphNode = { id: "r", labels: ["Person", "Founder"], properties: {} };
    const shown = async (el: React.ReactElement) => {
      const { unmount } = render(el);
      const out = chips(await screen.findByRole("dialog")).map((c) => [c.textContent, colour(c) !== null]);
      unmount();
      return out;
    };
    const today = [
      ["Person", true],
      ["Founder", true],
    ];
    const at = (n?: GraphNode) => <NodeDetailsCard name="R" labels={node.labels} node={n} properties={{}} anchor={anchor} sheet={false} onClose={() => {}} />;
    expect(await shown(<CategoryProvider>{at(node)}</CategoryProvider>)).toEqual(today);
    expect(await shown(<CategoryProvider categoryOf={byField}>{at()}</CategoryProvider>)).toEqual(today);
    expect(await shown(at(node))).toEqual(today);
  });
});

describe("hideProperties", () => {
  const paper = { title: "BERT", category: "nlp", year: 2018 };
  const keys = () => screen.getAllByRole("listitem").map((r) => within(r).getAllByText(/./)[0].textContent);

  it("leaves its keys off the details card, also one in propertyOrder", async () => {
    render(
      <CategoryProvider hideProperties={["category"]} propertyOrder={["category", "year"]}>
        <NodeDetailsCard name="BERT" labels={["Paper"]} properties={paper} anchor={anchor} sheet={false} onClose={() => {}} />
      </CategoryProvider>,
    );
    await screen.findByRole("dialog", { name: "BERT" });
    expect(keys()).toEqual(["year", "title"]);
  });

  it("leaves its keys off NodePopover and out of its +N more", async () => {
    const properties = Object.fromEntries(["a", "b", "c", "d", "e", "f", "g", "category"].map((k) => [k, k]));
    const node: GraphNode = { id: "p", labels: ["Paper"], properties };
    render(
      <CategoryProvider hideProperties={["category", "a"]}>
        <NodePopover node={node} anchor={anchor} pinned={false} onClose={() => {}} />
      </CategoryProvider>,
    );
    await screen.findByRole("dialog");
    expect(keys()).toEqual(["b", "c", "d", "e", "f", "g"]);
    expect(screen.queryByText(/more$/)).toBeNull();
  });

  it("without it, every key is listed", () => {
    render(
      <CategoryProvider>
        <PropertyList properties={paper} />
      </CategoryProvider>,
    );
    expect(keys()).toEqual(["title", "category", "year"]);
  });
});

describe("propertyOrder", () => {
  const paper = { abstract: "A study", doi: "10.1/x", title: "Compression", year: 2014 };
  const keys = () => screen.getAllByRole("listitem").map((r) => within(r).getAllByText(/./)[0].textContent);

  it("without it, the properties keep the engine's order", () => {
    render(
      <CategoryProvider>
        <PropertyList properties={paper} />
      </CategoryProvider>,
    );
    expect(keys()).toEqual(["abstract", "doi", "title", "year"]);
  });

  it("lists its keys first, in its order, skips one the item lacks and a repeat, then the rest", () => {
    render(
      <CategoryProvider propertyOrder={["title", "venue", "year", "title"]}>
        <PropertyList properties={paper} />
      </CategoryProvider>,
    );
    expect(keys()).toEqual(["title", "year", "abstract", "doi"]);
  });

  it("decides which 6 rows NodePopover shows", async () => {
    const properties = Object.fromEntries(["a", "b", "c", "d", "e", "f", "g", "title"].map((k) => [k, k]));
    const node: GraphNode = { id: "p", labels: ["Paper"], properties };
    render(
      <CategoryProvider propertyOrder={["title"]}>
        <NodePopover node={node} anchor={anchor} pinned={false} onClose={() => {}} />
      </CategoryProvider>,
    );
    await screen.findByRole("dialog");
    expect(keys()).toEqual(["title", "a", "b", "c", "d", "e"]);
    expect(screen.getByText("+2 more")).toBeInTheDocument();
  });
});

describe("RelationshipCard", () => {
  it("is a dialog named by the type, with both ends in words and its properties, and focuses itself", async () => {
    render(
      <RelationshipCard
        type="WORKS_AT"
        from="Richard Hendricks"
        to="Pied Piper"
        properties={{ since: 2014 }}
        anchor={anchor}
        sheet={false}
        onClose={() => {}}
      />,
    );
    const dialog = await screen.findByRole("dialog", { name: "WORKS_AT" });
    expect(within(dialog).getByText("from Richard Hendricks to Pied Piper")).toBeInTheDocument();
    expect(within(dialog).queryByText(/→/)).toBeNull();
    expect(
      within(dialog)
        .getAllByRole("listitem")
        .map((r) => r.textContent),
    ).toEqual(["since2014"]);
    await waitFor(() => expect(dialog).toHaveFocus());
    expect(dialog).toHaveAttribute("tabindex", "-1");
  });

  it("a relationship without a type is named Relationship", async () => {
    render(<RelationshipCard type="" from="a" to="b" properties={{}} anchor={anchor} sheet={false} onClose={() => {}} />);
    expect(await screen.findByRole("dialog", { name: "Relationship" })).toBeInTheDocument();
  });

  it("Escape closes it and focus goes back to the element that opened it", async () => {
    graphCanvas();
    const button = opener();
    const onClose = vi.fn();
    render(<RelationshipCard type="WORKS_AT" from="a" to="b" properties={{}} anchor={anchor} sheet={false} onClose={onClose} />);
    const dialog = await screen.findByRole("dialog", { name: "WORKS_AT" });
    await waitFor(() => expect(dialog).toHaveFocus());
    fireEvent.keyDown(dialog, { key: "Escape" });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(button).toHaveFocus();
  });

  it("when the element that opened it is gone, focus goes to the graph canvas", async () => {
    const canvas = graphCanvas();
    const button = opener();
    const onClose = vi.fn();
    render(<RelationshipCard type="WORKS_AT" from="a" to="b" properties={{}} anchor={anchor} sheet={false} onClose={onClose} />);
    const dialog = await screen.findByRole("dialog", { name: "WORKS_AT" });
    await waitFor(() => expect(dialog).toHaveFocus());
    // A node card's Properties button, unmounted as the details card opens
    button.remove();
    fireEvent.keyDown(dialog, { key: "Escape" });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(canvas).toHaveFocus();
  });

  it("hideUnderscored leaves the _ keys out", async () => {
    render(<RelationshipCard type="R" from="a" to="b" properties={{ _id: 1, w: 2 }} hideUnderscored anchor={anchor} sheet={false} onClose={() => {}} />);
    const dialog = await screen.findByRole("dialog", { name: "R" });
    expect(
      within(dialog)
        .getAllByRole("listitem")
        .map((r) => r.textContent),
    ).toEqual(["w2"]);
  });
});

describe("NodeDetailsCard", () => {
  it("is a dialog named by the node, its labels above, every property listed, focused on itself", async () => {
    const properties = Object.fromEntries(Array.from({ length: 9 }, (_, i) => [`k${i}`, i]));
    render(<NodeDetailsCard name="Richard" labels={["Person", "Founder"]} properties={properties} anchor={anchor} sheet={false} onClose={() => {}} />);
    const dialog = await screen.findByRole("dialog", { name: "Richard" });
    expect(within(dialog).getByText("Person")).toBeInTheDocument();
    expect(within(dialog).getByText("Founder")).toBeInTheDocument();
    expect(within(dialog).getAllByRole("listitem")).toHaveLength(9);
    await waitFor(() => expect(dialog).toHaveFocus());
  });

  it("a node without labels says Other above its name, as NodePopover does", async () => {
    render(<NodeDetailsCard name="x" labels={[]} properties={{}} anchor={anchor} sheet={false} onClose={() => {}} />);
    const dialog = await screen.findByRole("dialog", { name: "x" });
    expect(within(dialog).getByText("Other")).toBeInTheDocument();
  });
});

describe("AnchoredCard initialFocus card", () => {
  it("focuses the card itself, not its first button, which stays out of the tab order, and keeps its title as the name", async () => {
    render(
      <AnchoredCard title="Details" anchor={anchor} onClose={() => {}} initialFocus="card">
        <button>Inside</button>
      </AnchoredCard>,
    );
    const dialog = await screen.findByRole("dialog", { name: "Details" });
    await waitFor(() => expect(dialog).toHaveFocus());
    expect(dialog).toHaveAttribute("tabindex", "-1");
  });
});

const NODE: GraphNode = { id: "a", labels: ["Person"], properties: { _schema: true, name: "Richard", a_very_long_property_key: "x" } };

describe("NodePopover keys and hidden properties", () => {
  it("every key has a title with its full name", async () => {
    render(<NodePopover node={NODE} anchor={anchor} pinned={false} onClose={() => {}} />);
    const dialog = await screen.findByRole("dialog", { name: "Richard" });
    expect(within(dialog).getByText("a_very_long_property_key")).toHaveAttribute("title", "a_very_long_property_key");
  });

  it("hideUnderscored leaves out _ keys, and counts the rest for the more-line", async () => {
    const properties = { _schema: true, _schemaLabel: "Person", ...Object.fromEntries(Array.from({ length: 7 }, (_, i) => [`k${i}`, i])) };
    render(<NodePopover node={{ ...NODE, properties }} anchor={anchor} pinned={false} onClose={() => {}} hideUnderscored />);
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByText("_schema")).toBeNull();
    expect(within(dialog).getAllByRole("listitem")).toHaveLength(6);
    expect(within(dialog).getByText("+1 more")).toBeInTheDocument();
  });

  it("without hideUnderscored the _ keys show, as before", async () => {
    render(<NodePopover node={NODE} anchor={anchor} pinned={false} onClose={() => {}} />);
    expect(await screen.findByText("_schema")).toBeInTheDocument();
  });
});

describe("property list styles", () => {
  const css = readFileSync(path.join(import.meta.dirname, "../../src/graph/graph.css"), "utf8");
  const decls = (selector: string) => {
    const at = css.indexOf(`${selector} {`);
    expect(at, selector).toBeGreaterThanOrEqual(0);
    return css.slice(at, css.indexOf("}", at));
  };

  it("rows are hairlines with mono keys and values", () => {
    expect(decls(".gu-property-list li")).toMatch(/border-top:\s*1px solid var\(--gu-border\)/);
    expect(decls(".gu-property-key")).toMatch(/var\(--gu-font-mono\)/);
    expect(decls(".gu-property-value")).toMatch(/var\(--gu-font-mono\)/);
  });
});

describe("0.3.2 review: cards", () => {
  // A mounted GraphView watches presses; these tests stand in for one
  let unwatch: () => void = () => {};
  beforeEach(() => void (unwatch = watchPresses()));
  afterEach(() => unwatch());

  it("the relationship card is described by its ends, so they are read on arrival", async () => {
    render(<RelationshipCard type="KNOWS" from="Richard" to="Big Head" properties={{}} anchor={anchor} sheet={false} onClose={() => {}} />);
    expect(await screen.findByRole("dialog", { name: "KNOWS" })).toHaveAccessibleDescription("from Richard to Big Head");
  });

  it("NodeDetailsCard has the node's label chips above its name, Other without a label, and formats values", async () => {
    const view = render(
      <NodeDetailsCard
        name="Richard"
        labels={["Person", "Founder"]}
        properties={{ v: [1, 2] }}
        formatCell={(v) => (Array.isArray(v) ? "vector (2)" : undefined)}
        anchor={anchor}
        sheet={false}
        onClose={() => {}}
      />,
    );
    const dialog = await screen.findByRole("dialog", { name: "Richard" });
    expect([...dialog.querySelectorAll(".gu-label-chip")].map((c) => c.textContent)).toEqual(["Person", "Founder"]);
    expect(within(dialog).getByText("vector (2)")).toBeInTheDocument();
    view.unmount();
    render(<NodeDetailsCard name="x" labels={[]} properties={{}} anchor={anchor} sheet={false} onClose={() => {}} />);
    const other = await screen.findByRole("dialog", { name: "x" });
    expect([...other.querySelectorAll(".gu-label-chip")].map((c) => c.textContent)).toEqual(["Other"]);
  });

  it("NodePopover formats values with formatCell", async () => {
    render(
      <NodePopover
        node={{ id: "a", labels: ["Person"], properties: { name: "R", v: [1, 2] } }}
        anchor={anchor}
        pinned={false}
        onClose={() => {}}
        formatCell={(v) => (Array.isArray(v) ? "vector (2)" : undefined)}
      />,
    );
    expect(await screen.findByText("vector (2)")).toBeInTheDocument();
  });

  it("NodePopover gives focus back to the element that opened it, as the cards do", async () => {
    graphCanvas();
    const button = opener();
    const onClose = vi.fn();
    render(<NodePopover node={{ id: "a", labels: [], properties: { name: "R" } }} anchor={anchor} pinned={false} onClose={onClose} onExpand={() => {}} />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Expand neighbours" })).toHaveFocus());
    fireEvent.keyDown(screen.getByRole("button", { name: "Expand neighbours" }), { key: "Escape" });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(button).toHaveFocus();
  });

  /** A graph view's parts: its stage (where Sigma draws), its focus target, and a tools button of the app's own. */
  function graphParts() {
    const graph = document.createElement("div");
    graph.className = "gu-graph";
    graph.dataset.opener = "";
    const stage = document.createElement("div");
    stage.className = "gu-graph-stage";
    const drawn = document.createElement("canvas");
    stage.append(drawn);
    const canvas = document.createElement("div");
    canvas.className = "gu-graph-focus";
    canvas.tabIndex = 0;
    const tools = document.createElement("div");
    tools.className = "gu-float gu-graph-tools";
    const tool = document.createElement("button");
    tool.textContent = "Details";
    tools.append(tool);
    graph.append(stage, canvas, tools);
    document.body.append(graph);
    return { drawn, canvas, tool };
  }

  it("a card opened from a tools button inside the graph gives focus back to that button", async () => {
    const { tool } = graphParts();
    tool.focus();
    fireEvent.pointerDown(tool);
    const onClose = vi.fn();
    render(<RelationshipCard type="KNOWS" from="a" to="b" properties={{}} anchor={anchor} sheet={false} onClose={onClose} />);
    const dialog = await screen.findByRole("dialog", { name: "KNOWS" });
    await waitFor(() => expect(dialog).toHaveFocus());
    fireEvent.keyDown(dialog, { key: "Escape" });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(tool).toHaveFocus();
  });

  it("a press on the graph, then a key, then a card from the keyboard: focus goes back to where the keys were", async () => {
    const { drawn } = graphParts();
    const editor = opener();
    fireEvent.pointerDown(drawn);
    // A key after the press: the press is no longer the user's last input
    fireEvent.keyDown(editor, { key: "Enter" });
    const onClose = vi.fn();
    render(<RelationshipCard type="KNOWS" from="a" to="b" properties={{}} anchor={anchor} sheet={false} onClose={onClose} />);
    const dialog = await screen.findByRole("dialog", { name: "KNOWS" });
    await waitFor(() => expect(dialog).toHaveFocus());
    fireEvent.keyDown(dialog, { key: "Escape" });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(editor).toHaveFocus();
  });

  it("a card opened by a press on a graph gives focus to that graph, not to the element focused before", async () => {
    const { drawn: stage, canvas } = graphParts();
    const editor = opener();
    // A click on the graph never moves focus: the editor keeps it
    fireEvent.pointerDown(stage);
    const onClose = vi.fn();
    render(<RelationshipCard type="KNOWS" from="a" to="b" properties={{}} anchor={anchor} sheet={false} onClose={onClose} />);
    const dialog = await screen.findByRole("dialog", { name: "KNOWS" });
    await waitFor(() => expect(dialog).toHaveFocus());
    fireEvent.keyDown(dialog, { key: "Escape" });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(canvas).toHaveFocus();
    expect(editor).not.toHaveFocus();
  });
});

describe("0.3.2 review: card styles", () => {
  const css = (file: string) => readFileSync(path.join(import.meta.dirname, "../../src", file), "utf8");
  const rule = (text: string, selector: string) => {
    const at = text.indexOf(`${selector} {`);
    expect(at, selector).toBeGreaterThanOrEqual(0);
    return text.slice(at, text.indexOf("}", at));
  };

  it("properties are one grid: a key column per card, each row a subgrid with its hairline", () => {
    const graph = css("graph/graph.css");
    expect(rule(graph, ".gu-property-list")).toMatch(/display:\s*grid;[\s\S]*grid-template-columns:\s*fit-content\(40%\) minmax\(0, 1fr\)/);
    expect(rule(graph, ".gu-property-list li")).toMatch(/grid-template-columns:\s*subgrid[\s\S]*border-top:\s*1px solid var\(--gu-border\)/);
    expect(rule(graph, ".gu-property-key")).toMatch(/min-width:\s*72px/);
  });

  it("a focused sheet draws its focus ring inside, so all four sides show", () => {
    expect(rule(css("page/page.css"), ".gu-root.gu-card-sheet:focus-visible")).toMatch(/outline-offset:\s*calc\(-1 \* var\(--gu-focus-width\)\)/);
  });
});

describe("press watching", () => {
  function stage() {
    const graph = document.createElement("div");
    graph.className = "gu-graph";
    graph.dataset.opener = "";
    const drawn = document.createElement("div");
    drawn.className = "gu-graph-stage";
    const canvas = document.createElement("div");
    canvas.className = "gu-graph-focus";
    graph.append(drawn, canvas);
    document.body.append(graph);
    return { drawn, canvas };
  }

  it("keeps no press without a watch, and drops the one it kept when the last watch ends", () => {
    const { drawn, canvas } = stage();
    fireEvent.pointerDown(drawn);
    expect(pressedGraph()).toBeNull();
    const first = watchPresses();
    const second = watchPresses();
    fireEvent.pointerDown(drawn);
    expect(pressedGraph()).toBe(canvas);
    // One of two watches ends: still watching
    first();
    first();
    expect(pressedGraph()).toBe(canvas);
    second();
    expect(pressedGraph()).toBeNull();
    fireEvent.pointerDown(drawn);
    expect(pressedGraph()).toBeNull();
  });
});

describe("DerivedRelationshipCard", () => {
  it("names the node on the lower layer it goes through, and its ends, read only, and focuses itself", async () => {
    render(<DerivedRelationshipCard from="Richard" to="Jared" via="Palo Alto" anchor={anchor} sheet={false} onClose={() => {}} />);
    const dialog = await screen.findByRole("dialog", { name: "Through Palo Alto" });
    expect(within(dialog).getByText("Derived relationship")).toBeInTheDocument();
    expect(within(dialog).getByText("from Richard to Jared, through Palo Alto on the lower layer")).toBeInTheDocument();
    expect(within(dialog).queryByRole("textbox")).toBeNull();
    await waitFor(() => expect(dialog).toHaveFocus());
  });
});

describe("caption", () => {
  it("titles NodePopover by the provider's caption", async () => {
    const node: GraphNode = { id: "p", labels: ["Paper"], properties: { title: "BERT" } };
    render(
      <CategoryProvider caption={(n) => `paper ${n.id}`}>
        <NodePopover node={node} anchor={anchor} pinned={false} onClose={() => {}} />
      </CategoryProvider>,
    );
    expect(await screen.findByRole("dialog", { name: "paper p" })).toBeInTheDocument();
  });
});
