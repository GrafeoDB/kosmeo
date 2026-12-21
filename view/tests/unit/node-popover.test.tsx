import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { NodePopover, type GraphNode } from "../../src/index.js";

afterEach(() => {
  cleanup();
  document.querySelectorAll(".gu-graph, .gu-graph-focus, [data-opener]").forEach((e) => e.remove());
});

const NODE: GraphNode = { id: "a", labels: ["Person"], properties: { name: "Richard", role: "CEO" } };
const anchor = { x: 200, y: 120 };

function setup(props: Partial<Parameters<typeof NodePopover>[0]> = {}) {
  const onClose = vi.fn();
  // GraphView's focus target: the "Graph canvas" group, a tab stop
  const canvas = document.createElement("div");
  canvas.className = "gu-graph-focus";
  canvas.tabIndex = 0;
  document.body.append(canvas);
  render(<NodePopover node={NODE} anchor={anchor} pinned={false} onClose={onClose} {...props} />);
  return { onClose, canvas };
}

describe("NodePopover", () => {
  it("is a dialog named by the node and focuses the first button", async () => {
    setup({ onExpand: () => {}, onOpenProperties: () => {} });
    expect(await screen.findByRole("dialog", { name: "Richard" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Expand neighbours" })).toHaveFocus());
  });

  it("calls the handlers", async () => {
    const onExpand = vi.fn();
    const onUnpin = vi.fn();
    const onOpenProperties = vi.fn();
    setup({ pinned: true, onExpand, onUnpin, onOpenProperties });
    fireEvent.click(await screen.findByRole("button", { name: "Expand neighbours" }));
    fireEvent.click(screen.getByRole("button", { name: "Unpin" }));
    fireEvent.click(screen.getByRole("button", { name: "Properties" }));
    expect([onExpand, onUnpin, onOpenProperties].map((f) => f.mock.calls.length)).toEqual([1, 1, 1]);
  });

  it("a mounted card given a new anchor moves there", async () => {
    const at = (x: number, y: number) => <NodePopover node={NODE} anchor={{ x, y }} pinned={false} onClose={() => {}} />;
    const { rerender } = render(at(200, 120));
    await waitFor(() => expect(screen.getByRole("dialog").style.left).toBe("200px"));
    rerender(at(600, 500));
    await waitFor(() => expect(screen.getByRole("dialog").style.left).toBe("600px"));
    // jsdom has no room below the anchor, so the card sits flipped above it: the anchor's y less the 8px edge gap
    await waitFor(() => expect(screen.getByRole("dialog").style.top).toBe("492px"));
  });

  it("hides Unpin when not pinned", async () => {
    setup({ onUnpin: () => {}, onExpand: () => {} });
    await screen.findByRole("dialog");
    expect(screen.queryByRole("button", { name: "Unpin" })).toBeNull();
  });

  it("shows Unpin when pinned", async () => {
    setup({ pinned: true, onUnpin: () => {} });
    expect(await screen.findByRole("button", { name: "Unpin" })).toBeInTheDocument();
  });

  it("closes on Escape and returns focus to the canvas", async () => {
    const { onClose, canvas } = setup({ onExpand: () => {} });
    await waitFor(() => expect(screen.getByRole("button", { name: "Expand neighbours" })).toHaveFocus());
    fireEvent.keyDown(screen.getByRole("button", { name: "Expand neighbours" }), { key: "Escape" });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(canvas).toHaveFocus();
  });

  it("outside a GraphView, focus goes back where it was, and no element is made focusable", async () => {
    const onClose = vi.fn();
    const graph = document.createElement("div");
    graph.className = "gu-graph";
    const opener = document.createElement("button");
    opener.dataset.opener = "";
    document.body.append(graph, opener);
    opener.focus();
    render(<NodePopover node={NODE} anchor={anchor} pinned={false} onClose={onClose} onExpand={() => {}} />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Expand neighbours" })).toHaveFocus());
    fireEvent.keyDown(screen.getByRole("button", { name: "Expand neighbours" }), { key: "Escape" });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(opener).toHaveFocus();
    expect(graph).not.toHaveAttribute("tabindex");
  });

  it("with two graphs on the page, focus returns to the one under the anchor", async () => {
    const onClose = vi.fn();
    const graphAt = (left: number) => {
      const el = document.createElement("div");
      el.className = "gu-graph-focus";
      el.tabIndex = 0;
      el.getBoundingClientRect = () => new DOMRect(left, 0, 400, 400);
      document.body.append(el);
      return el;
    };
    graphAt(0);
    const second = graphAt(500);
    render(<NodePopover node={NODE} anchor={{ x: 700, y: 120 }} pinned={false} onClose={onClose} onExpand={() => {}} />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Expand neighbours" })).toHaveFocus());
    fireEvent.keyDown(screen.getByRole("button", { name: "Expand neighbours" }), { key: "Escape" });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(second).toHaveFocus();
  });

  it("lists at most 6 properties, then how many more", async () => {
    const properties = Object.fromEntries(Array.from({ length: 9 }, (_, i) => [`k${i}`, i]));
    setup({ node: { ...NODE, properties } });
    await screen.findByRole("dialog");
    expect(screen.getAllByRole("listitem")).toHaveLength(6);
    expect(screen.getByText("+3 more")).toBeInTheDocument();
  });

  it("shows no more-line for 6 properties", async () => {
    const properties = Object.fromEntries(Array.from({ length: 6 }, (_, i) => [`k${i}`, i]));
    setup({ node: { ...NODE, properties } });
    await screen.findByRole("dialog");
    expect(screen.queryByText(/more$/)).toBeNull();
  });

  it("shows Show neighbours only, Pin and Remove from view only when given, each called with the node's id", async () => {
    const onFocusNode = vi.fn();
    const onPin = vi.fn();
    const onRemove = vi.fn();
    const { rerender } = render(<NodePopover node={NODE} anchor={anchor} pinned={false} onClose={() => {}} onExpand={() => {}} />);
    await screen.findByRole("dialog");
    for (const name of ["Show neighbours only", "Pin", "Remove from view"]) expect(screen.queryByRole("button", { name })).toBeNull();
    rerender(<NodePopover node={NODE} anchor={anchor} pinned={false} onClose={() => {}} onFocusNode={onFocusNode} onPin={onPin} onRemove={onRemove} />);
    fireEvent.click(screen.getByRole("button", { name: "Show neighbours only" }));
    fireEvent.click(screen.getByRole("button", { name: "Pin" }));
    fireEvent.click(screen.getByRole("button", { name: "Remove from view" }));
    expect([onFocusNode, onPin, onRemove].map((f) => f.mock.calls)).toEqual([[["a"]], [["a"]], [["a"]]]);
  });

  it("a pinned node shows Unpin, not Pin", async () => {
    setup({ pinned: true, onPin: () => {}, onUnpin: () => {} });
    expect(await screen.findByRole("button", { name: "Unpin" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Pin" })).toBeNull();
  });

  it("reaches each action by Tab and runs it with Enter and Space", async () => {
    const onFocusNode = vi.fn();
    const onPin = vi.fn();
    const onRemove = vi.fn();
    setup({ onExpand: () => {}, onFocusNode, onPin, onRemove });
    await waitFor(() => expect(screen.getByRole("button", { name: "Expand neighbours" })).toHaveFocus());
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Show neighbours only" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Pin" })).toHaveFocus();
    await userEvent.keyboard(" ");
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Remove from view" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect([onFocusNode, onPin, onRemove].map((f) => f.mock.calls)).toEqual([[["a"]], [["a"]], [["a"]]]);
  });

  it("takes its actions' texts from the kit's texts, for an app that translates them", async () => {
    setup({
      pinned: true,
      onExpand: () => {},
      onFocusNode: () => {},
      onUnpin: () => {},
      onOpenProperties: () => {},
      onRemove: () => {},
      notes: {
        popoverExpand: "Nachbarn",
        popoverFocusNode: "Nur Nachbarn",
        popoverUnpin: "Lösen",
        popoverProperties: "Eigenschaften",
        popoverRemove: "Ausblenden",
      },
    });
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["Nachbarn", "Nur Nachbarn", "Eigenschaften", "Lösen", "Ausblenden"]);
  });

  it("shows Other for a node without labels", async () => {
    setup({ node: { ...NODE, labels: [] } });
    await screen.findByRole("dialog");
    expect(screen.getByText("Other")).toBeInTheDocument();
  });
});

describe("NodePopover sheet", () => {
  afterEach(() => document.querySelectorAll(".gu-shell").forEach((e) => e.remove()));

  it("is the same dialog, focused on its first action, with a Close button that closes it and returns focus", async () => {
    const { onClose, canvas } = setup({ sheet: true, onExpand: () => {}, onOpenProperties: () => {} });
    const dialog = await screen.findByRole("dialog", { name: "Richard" });
    expect(dialog).toHaveClass("gu-node-popover", "gu-node-popover-sheet");
    await waitFor(() => expect(screen.getByRole("button", { name: "Expand neighbours" })).toHaveFocus());
    fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(canvas).toHaveFocus();
  });

  it("closes on Escape and returns focus, as the popover does", async () => {
    const { onClose, canvas } = setup({ sheet: true, onExpand: () => {} });
    await waitFor(() => expect(screen.getByRole("button", { name: "Expand neighbours" })).toHaveFocus());
    fireEvent.keyDown(screen.getByRole("button", { name: "Expand neighbours" }), { key: "Escape" });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(canvas).toHaveFocus();
  });

  it("outside any view root context, renders inside the first view root on the page", async () => {
    const shell = document.createElement("div");
    shell.className = "gu-shell";
    shell.setAttribute("data-view-root", "");
    document.body.append(shell);
    setup({ sheet: true });
    expect((await screen.findByRole("dialog", { name: "Richard" })).parentElement).toBe(shell);
  });

  it("a sheet needs no anchor; a card does", () => {
    // Type-level: these compile, and the commented-out card without an anchor does not
    const phone = Math.random() > 2;
    const ok = [
      <NodePopover key="a" node={NODE} sheet pinned={false} onClose={() => {}} />,
      <NodePopover key="b" node={NODE} anchor={anchor} sheet={phone} pinned={false} onClose={() => {}} />,
      <NodePopover key="c" node={NODE} anchor={anchor} pinned={false} onClose={() => {}} />,
    ];
    // @ts-expect-error a card without an anchor
    const card = <NodePopover node={NODE} pinned={false} onClose={() => {}} />;
    // @ts-expect-error a sheet that may be a card still needs one
    const maybe = <NodePopover node={NODE} sheet={phone} pinned={false} onClose={() => {}} />;
    expect([...ok, card, maybe]).toHaveLength(5);
  });

  it("outside a shell, it renders in the body", async () => {
    setup({ sheet: true });
    expect((await screen.findByRole("dialog", { name: "Richard" })).parentElement).toBe(document.body);
  });

  it("the popover has no Close button and is not a sheet", async () => {
    setup({ onExpand: () => {} });
    const dialog = await screen.findByRole("dialog", { name: "Richard" });
    expect(dialog).not.toHaveClass("gu-node-popover-sheet");
    expect(within(dialog).queryByRole("button", { name: "Close" })).toBeNull();
  });
});

describe("NodePopover vector values", () => {
  it("a Float32Array property shows as a list of numbers", async () => {
    setup({ node: { ...NODE, properties: { embedding: new Float32Array([0.5, 0.1]) } } });
    expect(await screen.findByText("[0.5,0.1]")).toBeInTheDocument();
  });
});
