import { it, expect, vi } from "vitest";
import { installEditorHistoryNavigationShortcut } from "./workspace_editor_navigation";

it("uses editor-local Orca history bindings for macOS, Windows and mouse buttons", () => {
  const navigate = vi.fn((_direction: string) => true);
  const element = document.createElement("div");
  const press = (key: string, modifiers: KeyboardEventInit) =>
    element.dispatchEvent(new KeyboardEvent("keydown", { key, cancelable: true, ...modifiers }));
  const stopMac = installEditorHistoryNavigationShortcut(element, navigate, true);
  expect(press("-", { ctrlKey: true })).toBe(false);
  expect(press("_", { ctrlKey: true, shiftKey: true })).toBe(false);
  expect(press("-", { ctrlKey: true, repeat: true })).toBe(true);
  expect(press("-", { ctrlKey: true, isComposing: true })).toBe(true);
  stopMac();
  const stopWindows = installEditorHistoryNavigationShortcut(element, navigate, false);
  expect(press("ArrowLeft", { altKey: true })).toBe(false);
  expect(press("ArrowRight", { altKey: true })).toBe(false);
  element.dispatchEvent(new MouseEvent("mouseup", { button: 3 }));
  stopWindows();
  expect(press("ArrowRight", { altKey: true })).toBe(true);
  expect(navigate.mock.calls.map(([dir]) => dir)).toEqual([
    "back",
    "forward",
    "back",
    "forward",
    "back",
  ]);
});
