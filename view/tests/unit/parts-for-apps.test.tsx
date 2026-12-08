import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AnchoredCard, Menu, MenuButton, MenuItem, MenuPopup } from "../../src/index.js";

afterEach(cleanup);

describe("AnchoredCard", () => {
  it("is a dialog named by its title, with a header above it, focusing its first field", async () => {
    render(
      <AnchoredCard title="New node" anchor={{ x: 100, y: 100 }} onClose={() => {}} header={<span>Person</span>}>
        <input aria-label="Name" />
      </AnchoredCard>,
    );
    const dialog = await screen.findByRole("dialog", { name: "New node" });
    expect(dialog).toHaveClass("gu-card");
    expect(within(dialog).getByText("Person").compareDocumentPosition(within(dialog).getByText("New node"))).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Name" })).toHaveFocus());
  });

  it("gives its content close, and calls onClose once it has closed; returnFocus takes focus", async () => {
    const onClose = vi.fn();
    const back = document.createElement("button");
    document.body.append(back);
    render(
      <AnchoredCard title="New node" anchor={{ x: 100, y: 100 }} onClose={onClose} returnFocus={() => back}>
        {(close) => (
          <button type="button" onClick={close}>
            Save
          </button>
        )}
      </AnchoredCard>,
    );
    fireEvent.click(await screen.findByRole("button", { name: "Save" }));
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(back).toHaveFocus();
    back.remove();
  });

  it('initialFocus "none" leaves focus to the content', async () => {
    render(
      <>
        <button type="button">outside</button>
        <AnchoredCard title="New node" anchor={{ x: 100, y: 100 }} onClose={() => {}} initialFocus="none">
          <input aria-label="Name" />
        </AnchoredCard>
      </>,
    );
    const outside = screen.getByRole("button", { name: "outside" });
    outside.focus();
    const dialog = await screen.findByRole("dialog", { name: "New node" });
    expect(within(dialog).getByRole("textbox", { name: "Name" })).not.toHaveFocus();
    expect(outside).toHaveFocus();
  });

  it("first-field prefers a field to a button before it, in the header or the content", async () => {
    render(
      <AnchoredCard title="New node" anchor={{ x: 100, y: 100 }} onClose={() => {}} header={<button type="button">Labels</button>}>
        <button type="button">Pick a label</button>
        <input aria-label="Name" />
      </AnchoredCard>,
    );
    await screen.findByRole("dialog", { name: "New node" });
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Name" })).toHaveFocus());
  });

  it("Escape closes it, calls onClose, and focus goes back to where it was", async () => {
    const onClose = vi.fn();
    function Opener() {
      const [open, setOpen] = useState(false);
      return (
        <>
          <button type="button" onClick={() => setOpen(true)}>
            New node
          </button>
          {open ? (
            <AnchoredCard title="Create" anchor={{ x: 100, y: 100 }} onClose={() => (onClose(), setOpen(false))}>
              <input aria-label="Name" />
            </AnchoredCard>
          ) : null}
        </>
      );
    }
    render(<Opener />);
    const opener = screen.getByRole("button", { name: "New node" });
    await userEvent.click(opener);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Name" })).toHaveFocus());
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(opener).toHaveFocus();
  });

  it("a click outside closes it", async () => {
    const onClose = vi.fn();
    render(
      <>
        <button type="button">elsewhere</button>
        <AnchoredCard title="New node" anchor={{ x: 100, y: 100 }} onClose={onClose}>
          <input aria-label="Name" />
        </AnchoredCard>
      </>,
    );
    await screen.findByRole("dialog", { name: "New node" });
    await userEvent.click(screen.getByRole("button", { name: "elsewhere" }));
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  });

  it("as a sheet has a Close button", async () => {
    const onClose = vi.fn();
    render(
      <AnchoredCard title="New node" sheet onClose={onClose}>
        <input aria-label="Name" />
      </AnchoredCard>,
    );
    const dialog = await screen.findByRole("dialog", { name: "New node" });
    expect(dialog).toHaveClass("gu-card-sheet");
    fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  });
});

describe("MenuItem description", () => {
  it("is a muted line under the label, read as the item's description, not its name", async () => {
    render(
      <Menu>
        <MenuButton>Compare</MenuButton>
        <MenuPopup>
          <MenuItem value="current" description="Run the editor query in every language of this mode.">
            Compare this query
          </MenuItem>
        </MenuPopup>
      </Menu>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Compare" }));
    const item = await screen.findByRole("menuitem", { name: "Compare this query" });
    expect(item).toHaveAccessibleDescription("Run the editor query in every language of this mode.");
    expect(item.querySelector(".gu-menu-item-description")).toHaveTextContent("Run the editor query");
  });
});

describe("a slot given false or an empty string is left out", () => {
  // As an app writes them: `content={showModel && <ModelCard />}`
  for (const empty of [false, ""] as const) {
    it(`MenuItem description={${JSON.stringify(empty)}} adds no description`, async () => {
      render(
        <Menu>
          <MenuButton>Compare</MenuButton>
          <MenuPopup>
            <MenuItem value="current" description={empty}>
              Compare this query
            </MenuItem>
          </MenuPopup>
        </Menu>,
      );
      await userEvent.click(screen.getByRole("button", { name: "Compare" }));
      const item = await screen.findByRole("menuitem", { name: "Compare this query" });
      expect(item).not.toHaveAttribute("aria-describedby");
      expect(item.querySelector(".gu-menu-item-description")).toBeNull();
    });
  }
});

describe("MenuItem description with the app's own ids", () => {
  it("keeps the app's aria-describedby after the description, and the app's aria-labelledby as the name", async () => {
    render(
      <>
        <span id="why">Needs a database.</span>
        <span id="name">Compare now</span>
        <Menu>
          <MenuButton>Compare</MenuButton>
          <MenuPopup>
            <MenuItem value="current" description="In every language." aria-describedby="why" aria-labelledby="name">
              Compare this query
            </MenuItem>
          </MenuPopup>
        </Menu>
      </>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Compare" }));
    const item = await screen.findByRole("menuitem", { name: "Compare now" });
    expect(item).toHaveAccessibleDescription("In every language. Needs a database.");
  });
});
