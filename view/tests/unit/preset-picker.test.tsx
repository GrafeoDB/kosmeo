import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PresetPicker, PRESETS, ThemeProvider, VIEW_NOTES, type CustomPreset, type PresetPickerProps } from "../../src/index.js";

afterEach(cleanup);

const OCEAN: CustomPreset = { name: "ocean", dark: { data: ["#112233", "#223344", "#334455", "#445566", "#556677", "#667788", "#778899", "#8899aa"] } };

/** A picker under a ThemeProvider whose preset it drives, as an app keeps them. */
function App(props: Partial<PresetPickerProps> & { onPick?: (name: string) => void }) {
  const [preset, setPreset] = useState("kosmeo");
  return (
    <ThemeProvider preset={(props.presets?.[preset] as CustomPreset | undefined) ?? (preset as keyof typeof PRESETS)}>
      <PresetPicker
        value={preset}
        onChange={(name) => {
          props.onPick?.(name);
          setPreset(name);
        }}
        {...props}
      />
    </ThemeProvider>
  );
}

const trigger = () => screen.getByRole("combobox", { name: VIEW_NOTES.presetLabel });

describe("PresetPicker", () => {
  it("is a combobox named by its visible label, showing the chosen preset's name", () => {
    render(<App />);
    expect(screen.getByText(VIEW_NOTES.presetLabel)).toBeVisible();
    expect(trigger()).toHaveTextContent("kosmeo");
  });

  it("lists the kit's five presets by name, then an app's own, each with its 8 category colours", async () => {
    render(<App presets={{ ocean: OCEAN }} />);
    await userEvent.click(trigger());
    const list = await screen.findByRole("listbox");
    const options = within(list).getAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual(["kosmeo", "Neutral", "High contrast", "Colour-blind", "Print", "ocean"]);
    // The swatches stay out of the name: on the theme showing (dark), in the preset's colours
    expect(options[5]).toHaveAccessibleName("ocean");
    const colours = (option: HTMLElement) => [...option.querySelectorAll<HTMLElement>(".gu-swatch")].map((s) => s.style.getPropertyValue("--gu-swatch"));
    expect(colours(options[5])).toEqual(OCEAN.dark!.data);
    expect(colours(options[0])).toEqual(PRESETS.kosmeo.dark.data);
    // Print's swatches take its shapes, a circle carrying none
    const shapes = [...options[4].querySelectorAll<HTMLElement>(".gu-swatch")].map((s) => s.dataset.shape ?? "circle");
    expect(shapes).toEqual(PRESETS.print.shapes);
    expect(options[0]).toHaveAttribute("aria-selected", "true");
  });

  it("calls onChange with the picked preset's name, and the ThemeProvider takes it", async () => {
    const onPick = vi.fn();
    render(<App presets={{ ocean: OCEAN }} onPick={onPick} />);
    await userEvent.click(trigger());
    await userEvent.click(await screen.findByRole("option", { name: "High contrast" }));
    expect(onPick).toHaveBeenLastCalledWith("high-contrast");
    await waitFor(() => expect(document.querySelector(".gu-theme")).toHaveAttribute("data-preset", "high-contrast"));
    expect(trigger()).toHaveTextContent("High contrast");
    await userEvent.click(trigger());
    await userEvent.click(await screen.findByRole("option", { name: "ocean" }));
    expect(onPick).toHaveBeenLastCalledWith("ocean");
  });

  it("works by keyboard: Tab to it, the arrows open the list and move, Enter picks", async () => {
    const onPick = vi.fn();
    render(
      <>
        <button type="button">before</button>
        <App onPick={onPick} />
      </>,
    );
    screen.getByRole("button", { name: "before" }).focus();
    await userEvent.tab();
    expect(trigger()).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    await waitFor(() => expect(onPick).toHaveBeenCalledOnce());
    expect(onPick.mock.calls[0][0]).not.toBe("kosmeo");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    expect(trigger()).toHaveFocus();
  });

  it("takes its label and names from the kit's texts, for an app that translates them", async () => {
    render(<App notes={{ presetLabel: "Farben", presetName: (name) => (name === "print" ? "Druck" : name) }} />);
    const combobox = screen.getByRole("combobox", { name: "Farben" });
    await userEvent.click(combobox);
    expect(await screen.findByRole("option", { name: "Druck" })).toBeInTheDocument();
    await act(async () => {});
  });
});
