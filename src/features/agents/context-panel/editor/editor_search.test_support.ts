import { vi } from "vitest";
import type { EditorSearchKeymapActions } from "./editor_search";

export function keymapActions(
  overrides: Partial<EditorSearchKeymapActions> = {},
): EditorSearchKeymapActions {
  return {
    openFind: vi.fn(() => true),
    openReplace: vi.fn(() => true),
    findNext: vi.fn(() => true),
    findPrevious: vi.fn(() => true),
    close: vi.fn(() => false),
    ...overrides,
  };
}
