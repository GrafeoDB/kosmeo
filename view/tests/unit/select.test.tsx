import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Field, FieldDescription, FieldError, FieldLabel } from "@ui-sdk/react/field";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Select, type SelectOption, type SelectProps } from "../../src/index.js";

afterEach(cleanup);

const ROLES: SelectOption[] = [
  { value: "admin", label: "Admin", detail: "Every database, and the tokens" },
  { value: "reader", label: "Reader", detail: "Reads the databases it is given" },
  { value: "writer", label: "Writer" },
];

/** A Select that keeps its own value, as an app does; `onPick` hears each change. */
function Kept(props: Partial<SelectProps> & { onPick?: (value: string) => void }) {
  const [value, setValue] = useState<string | null>("admin");
  return (
    <Select
      options={ROLES}
      value={value}
      onChange={(next) => {
        props.onPick?.(next);
        setValue(next);
      }}
      {...props}
    />
  );
}

describe("Select", () => {
  it("without a label, inside a UI SDK Field, is named and described by the field and marked by its invalid", () => {
    render(
      <Field invalid>
        <FieldLabel>Role</FieldLabel>
        <Kept />
        <FieldDescription>What the token may do.</FieldDescription>
        <FieldError>Pick a role.</FieldError>
      </Field>,
    );
    const combobox = screen.getByRole("combobox", { name: "Role" });
    expect(combobox).toHaveAccessibleDescription(/What the token may do\./);
    expect(combobox).toHaveAccessibleDescription(/Pick a role\./);
    expect(combobox).toHaveAttribute("aria-invalid", "true");
    expect(document.querySelector(".gu-select-label")).toBeNull();
  });

  it("aria-label names a trigger with no label showing", () => {
    render(<Kept aria-label="Query language" />);
    expect(screen.getByRole("combobox", { name: "Query language" })).toHaveTextContent("Admin");
    expect(document.querySelector(".gu-select-label")).toBeNull();
  });

  it("disabled can't be focused or opened", async () => {
    const onPick = vi.fn();
    render(
      <>
        <button type="button">before</button>
        <Kept label="Role" disabled onPick={onPick} />
      </>,
    );
    const combobox = screen.getByRole("combobox", { name: "Role" });
    expect(combobox).toBeDisabled();
    await userEvent.click(combobox);
    screen.getByRole("button", { name: "before" }).focus();
    await userEvent.tab();
    expect(combobox).not.toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(onPick).not.toHaveBeenCalled();
  });

  it("puts id, aria-invalid and aria-describedby on the trigger", () => {
    render(
      <>
        <Kept label="Metric" id="metric" aria-invalid aria-describedby="metric-error" />
        <p id="metric-error">Pick a metric the index takes.</p>
      </>,
    );
    const combobox = screen.getByRole("combobox", { name: "Metric" });
    expect(combobox).toHaveAttribute("id", "metric");
    expect(combobox).toHaveAttribute("aria-invalid", "true");
    expect(combobox).toHaveAccessibleDescription("Pick a metric the index takes.");
    expect(document.getElementById("metric")).toBe(combobox);
  });

  it("autoFocus focuses the trigger", () => {
    render(<Kept label="Type" autoFocus />);
    expect(screen.getByRole("combobox", { name: "Type" })).toHaveFocus();
  });

  it("an option's detail shows in the list under its name, read after it, and never on the trigger", async () => {
    render(<Kept label="Role" />);
    const combobox = screen.getByRole("combobox", { name: "Role" });
    expect(combobox).toHaveTextContent(/^Admin$/);
    await userEvent.click(combobox);
    const list = await screen.findByRole("listbox");
    const admin = within(list).getByRole("option", { name: "Admin Every database, and the tokens" });
    expect(within(admin).getByText("Admin")).toHaveClass("gu-select-item-name");
    expect(within(admin).getByText("Every database, and the tokens")).toHaveClass("gu-select-item-detail");
    // An option without one is its name alone
    expect(within(list).getByRole("option", { name: "Writer" }).querySelector(".gu-select-item-detail")).toBeNull();
    await userEvent.click(within(list).getByRole("option", { name: /^Reader/ }));
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    expect(combobox).toHaveTextContent(/^Reader$/);
  });

  it("works by keyboard: Tab to it, the arrows open the list and move, Enter picks; typeahead matches the name", async () => {
    const onPick = vi.fn();
    render(
      <>
        <button type="button">before</button>
        <Kept label="Role" onPick={onPick} />
      </>,
    );
    screen.getByRole("button", { name: "before" }).focus();
    await userEvent.tab();
    const combobox = screen.getByRole("combobox", { name: "Role" });
    expect(combobox).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{ArrowDown}{Enter}");
    await waitFor(() => expect(onPick).toHaveBeenLastCalledWith("reader"));
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    expect(combobox).toHaveFocus();
    // Typed on the closed trigger: "w" finds Writer by its name
    await userEvent.keyboard("w");
    await waitFor(() => expect(onPick).toHaveBeenLastCalledWith("writer"));
    await act(async () => {});
  });
});
