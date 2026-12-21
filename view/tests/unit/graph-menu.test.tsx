import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { StrictMode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Menu, MenuTrigger } from "@ui-sdk/react/menu";
import {
  GraphMenu,
  MenuButton,
  MenuGroup,
  MenuGroupLabel,
  MenuItem,
  MenuPopup,
  MenuSeparator,
  ThemeProvider,
  type GraphTarget,
  type MenuPopupProps,
} from "../../src/index.js";

// jsdom has no scrollIntoView, which the menu calls on the focused item
Element.prototype.scrollIntoView ??= () => {};

afterEach(cleanup);

const NODE: GraphTarget = { kind: "node", id: "a" };
const EDGE: GraphTarget = { kind: "edge", id: "e" };
const STAGE: GraphTarget = { kind: "stage", graph: { x: 1, y: 2 } };
const point = { x: 200, y: 120 };

function setup(target: GraphTarget | null, canEdit = true, returnFocus?: () => HTMLElement | null) {
  const onAction = vi.fn();
  const onClose = vi.fn();
  render(<GraphMenu target={target} point={point} onAction={onAction} onClose={onClose} canEdit={canEdit} returnFocus={returnFocus} />);
  return { onAction, onClose };
}

const names = () => screen.getAllByRole("menuitem").map((i) => i.textContent);

describe("GraphMenu", () => {
  it("lists New node for the stage", async () => {
    setup(STAGE);
    await screen.findByRole("menu");
    expect(names()).toEqual(["New node"]);
  });

  it("with no actions for the target it opens nothing and calls onClose once, so the app's open state ends", async () => {
    const { onClose } = setup(STAGE, false);
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(screen.queryByRole("menu")).toBeNull();
    cleanup();
    const edge = setup(EDGE, false);
    await waitFor(() => expect(edge.onClose).toHaveBeenCalledOnce());
  });

  it("in StrictMode a target with no actions still calls onClose once", async () => {
    const onClose = vi.fn();
    render(
      <StrictMode>
        <GraphMenu target={STAGE} point={point} onAction={() => {}} onClose={onClose} canEdit={false} />
      </StrictMode>,
    );
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    await new Promise((done) => setTimeout(done, 20));
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("a menu kept mounted calls onClose again for the same empty target after a null one", async () => {
    const onClose = vi.fn();
    const menu = (target: GraphTarget | null) => <GraphMenu target={target} point={point} onAction={() => {}} onClose={onClose} canEdit={false} />;
    const { rerender } = render(menu(STAGE));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    rerender(menu(null));
    rerender(menu(STAGE));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(2));
  });

  it("lists the node items", async () => {
    setup(NODE);
    await screen.findByRole("menu");
    expect(names()).toEqual(["Edit", "Connect from here", "Expand neighbours", "Delete"]);
  });

  it("lists the edge items", async () => {
    setup(EDGE);
    await screen.findByRole("menu");
    expect(names()).toEqual(["Edit", "Delete"]);
  });

  it("keeps only Expand neighbours on a node when it cannot edit", async () => {
    setup(NODE, false);
    await screen.findByRole("menu");
    expect(names()).toEqual(["Expand neighbours"]);
  });

  it("opens nothing for a stage or an edge when it cannot edit, or without a target", () => {
    for (const t of [STAGE, EDGE, null]) {
      setup(t, false);
      expect(screen.queryByRole("menu")).toBeNull();
      cleanup();
    }
    setup(null);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("announces Delete as the last item", async () => {
    setup(NODE);
    await screen.findByRole("menu");
    const items = screen.getAllByRole("menuitem");
    expect(items.at(-1)).toHaveAccessibleName("Delete");
    expect(screen.getByRole("menuitem", { name: "Delete" })).toBe(items.at(-1));
  });

  it("moves with arrows, Home and End, and Enter fires the action", async () => {
    const user = userEvent.setup();
    const { onAction } = setup(NODE);
    await screen.findByRole("menu");
    await waitFor(() => expect(screen.getByRole("menu").contains(document.activeElement)).toBe(true));
    await user.keyboard("{End}");
    expect(screen.getByRole("menuitem", { name: "Delete" })).toHaveFocus();
    await user.keyboard("{Home}");
    expect(screen.getByRole("menuitem", { name: "Edit" })).toHaveFocus();
    await user.keyboard("{ArrowDown}");
    expect(screen.getByRole("menuitem", { name: "Connect from here" })).toHaveFocus();
    await user.keyboard("{ArrowUp}{ArrowDown}{ArrowDown}");
    expect(screen.getByRole("menuitem", { name: "Expand neighbours" })).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(onAction).toHaveBeenCalledWith("expand");
  });

  it("reports each action name", async () => {
    const { onAction } = setup(NODE);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Connect from here" }));
    expect(onAction).toHaveBeenCalledWith("connect");
  });

  it("closes on Escape and returns focus to returnFocus", async () => {
    const user = userEvent.setup();
    const target = document.createElement("button");
    document.body.append(target);
    const { onClose } = setup(NODE, true, () => target);
    await screen.findByRole("menu");
    await waitFor(() => expect(screen.getByRole("menu").contains(document.activeElement)).toBe(true));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(screen.queryByRole("menu")).toBeNull();
    // Focus returns after the close, in an effect or a later task: wait for it
    await waitFor(() => expect(target).toHaveFocus());
    target.remove();
  });

  it("a mounted menu given a new point moves there", async () => {
    const at = (x: number, y: number) => <GraphMenu target={NODE} point={{ x, y }} onAction={() => {}} onClose={() => {}} canEdit />;
    const { rerender } = render(at(200, 120));
    await waitFor(() => expect(screen.getByRole("menu").style.left).toBe("200px"));
    rerender(at(600, 500));
    await waitFor(() => expect(screen.getByRole("menu").style.left).toBe("600px"));
  });
});

describe("the menu part", () => {
  it("MenuPopup and its items render with the roles and classes GraphMenu has", async () => {
    render(
      <Menu>
        <MenuTrigger>Compare</MenuTrigger>
        <MenuPopup aria-label="Compare" className="app-compare">
          <MenuGroup>
            <MenuGroupLabel>Compare syntax</MenuGroupLabel>
            <MenuItem value="this">Compare this query</MenuItem>
            <MenuSeparator />
            <MenuItem value="gone" destructive>
              Delete
            </MenuItem>
          </MenuGroup>
        </MenuPopup>
      </Menu>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Compare" }));
    const menu = await screen.findByRole("menu", { name: "Compare" });
    expect(menu).toHaveClass("gu-root", "gu-menu", "app-compare");
    // In the body, as GraphMenu's, so a clipped app area never cuts it off
    expect(menu.parentElement?.closest(".gu-results, main")).toBeNull();
    const group = screen.getByRole("group", { name: "Compare syntax" });
    expect(within(group).getByText("Compare syntax")).toHaveClass("gu-menu-label");
    expect(screen.getAllByRole("menuitem").map((i) => i.className.split(" ")[0])).toEqual(["gu-menu-item", "gu-menu-item"]);
    expect(screen.getByRole("menuitem", { name: "Delete" })).toHaveAttribute("data-destructive");
    expect(screen.getByRole("separator")).toHaveClass("gu-menu-separator");

    cleanup();
    setup(NODE);
    const graphMenu = await screen.findByRole("menu", { name: "Graph actions" });
    expect(graphMenu).toHaveClass("gu-root", "gu-menu", "gu-graph-menu");
    for (const item of screen.getAllByRole("menuitem")) expect(item).toHaveClass("gu-menu-item");
    expect(screen.getByRole("separator")).toHaveClass("gu-menu-separator");
  });

  it("MenuPopup carries the preset's tokens into the body, and the app's own style still wins", async () => {
    const { container } = render(
      <ThemeProvider preset="high-contrast">
        <Menu>
          <MenuTrigger>Compare</MenuTrigger>
          <MenuPopup aria-label="Compare" style={{ maxHeight: "200px" }}>
            <MenuItem value="this">Compare this query</MenuItem>
          </MenuPopup>
        </Menu>
      </ThemeProvider>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Compare" }));
    const menu = await screen.findByRole("menu", { name: "Compare" });
    const root = container.querySelector<HTMLElement>(".gu-theme");
    const names = [...(root?.style ?? [])].filter((name) => name.startsWith("--gu-"));
    expect(names.length).toBeGreaterThan(0);
    for (const name of names) expect(menu.style.getPropertyValue(name)).toBe(root?.style.getPropertyValue(name));
    expect(menu.style.maxHeight).toBe("200px");
  });

  it("MenuButton is a menu trigger in the button look: named, opens its menu, takes variant and size", async () => {
    render(
      <Menu>
        <MenuButton className="app-trigger">Compare</MenuButton>
        <MenuPopup aria-label="Compare">
          <MenuItem value="this">Compare this query</MenuItem>
        </MenuPopup>
      </Menu>,
    );
    const trigger = screen.getByRole("button", { name: "Compare" });
    expect(trigger).toHaveClass("gu-button", "gu-button-secondary", "app-trigger");
    expect(trigger).not.toHaveClass("gu-button-sm");
    expect(trigger).toHaveAttribute("aria-haspopup", "menu");
    await userEvent.click(trigger);
    expect(await screen.findByRole("menu", { name: "Compare" })).toBeInTheDocument();
    expect(trigger).toHaveAttribute("aria-expanded", "true");

    cleanup();
    render(
      <Menu>
        <MenuButton variant="ghost" size="sm" disabled>
          More
        </MenuButton>
        <MenuPopup aria-label="More">
          <MenuItem value="a">A</MenuItem>
        </MenuPopup>
      </Menu>,
    );
    const more = screen.getByRole("button", { name: "More" });
    expect(more).toHaveClass("gu-button", "gu-button-ghost", "gu-button-sm");
    expect(more).toBeDisabled();
  });

  it("MenuPopup finalFocus: an element or a function takes focus on close; false leaves it where the app put it", async () => {
    const user = userEvent.setup();
    const compare = (finalFocus: MenuPopupProps["finalFocus"], onAction?: () => void) => (
      <>
        <Menu onAction={onAction}>
          <MenuButton>Compare</MenuButton>
          <MenuPopup aria-label="Compare" finalFocus={finalFocus}>
            <MenuItem value="this">Compare this query</MenuItem>
          </MenuPopup>
        </Menu>
        <button type="button">Results</button>
      </>
    );
    const choose = async () => {
      await user.click(screen.getByRole("button", { name: "Compare" }));
      await user.click(await screen.findByRole("menuitem", { name: "Compare this query" }));
      await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    };

    // Default: back to the trigger
    render(compare(undefined));
    await choose();
    await waitFor(() => expect(screen.getByRole("button", { name: "Compare" })).toHaveFocus());
    cleanup();

    // An element, and a function that finds one
    const { rerender } = render(compare(undefined));
    rerender(compare(screen.getByRole("button", { name: "Results" })));
    await choose();
    await waitFor(() => expect(screen.getByRole("button", { name: "Results" })).toHaveFocus());
    cleanup();
    render(compare(() => screen.getByRole("button", { name: "Results" })));
    await choose();
    await waitFor(() => expect(screen.getByRole("button", { name: "Results" })).toHaveFocus());
    cleanup();

    // false: the menu moves focus nowhere on close
    render(compare(false));
    await choose();
    await new Promise((r) => setTimeout(r, 50));
    expect(screen.getByRole("button", { name: "Compare" })).not.toHaveFocus();
    cleanup();

    // ... so the app moves it itself, later (as the IDE's phone view switch does), and the menu does not take it back
    let results: HTMLElement | null = null;
    render(compare(false, () => setTimeout(() => results?.focus(), 0)));
    results = screen.getByRole("button", { name: "Results" });
    await choose();
    await waitFor(() => expect(results).toHaveFocus());
    await new Promise((r) => setTimeout(r, 50));
    expect(results).toHaveFocus();
    expect(screen.getByRole("button", { name: "Compare" })).not.toHaveFocus();
  });
});
