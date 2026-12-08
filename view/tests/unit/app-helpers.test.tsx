import { describe, expect, it } from "vitest";
import { isEditableTarget } from "../../src/index.js";

describe("isEditableTarget", () => {
  it("is true where a key belongs to the element: text fields, editable text, dialogs, menus and listboxes", () => {
    document.body.innerHTML = `
      <input id="input" /><textarea id="textarea"></textarea><select id="select"></select>
      <div id="editable" contenteditable="true"></div>
      <div role="dialog"><button id="in-dialog"></button></div>
      <dialog open><button id="in-native-dialog"></button></dialog>
      <div role="alertdialog"><button id="in-alert"></button></div>
      <div role="menu"><div id="in-menu" role="menuitem"></div></div>
      <div role="listbox"><div id="in-listbox" role="option"></div></div>
      <button id="button"></button><div id="plain"></div>`;
    const at = (id: string) => document.getElementById(id);
    // jsdom has no isContentEditable: the attribute stands in for it
    Object.defineProperty(at("editable")!, "isContentEditable", { value: true });
    for (const id of ["input", "textarea", "select", "editable", "in-dialog", "in-native-dialog", "in-alert", "in-menu", "in-listbox"]) {
      expect(isEditableTarget(at(id)), id).toBe(true);
    }
    for (const id of ["button", "plain"]) expect(isEditableTarget(at(id)), id).toBe(false);
    expect(isEditableTarget(null)).toBe(false);
    expect(isEditableTarget(window)).toBe(false);
  });
});
