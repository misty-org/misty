import { act, renderHook } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { showInFiles, useShownInFiles } from "./show_in_files";
import type { TabsStore } from "./store/tabs_store";

const go = vi.fn();
const focusItems = vi.fn();
const pane = { store: { getState: () => ({ go }) } };
const tabs = {
  getState: () => ({
    active: "one",
    sides: [{ id: "one", open: "tab", tabs: [{ id: "tab", pane }] }],
    focusItems,
  }),
} as unknown as TabsStore;

it("waits for a Files page in use, goes there once, and selects the item", () => {
  act(() => showInFiles({ kind: "disk", path: "/a" }, ["/a/b.txt"]));
  const { rerender } = renderHook(({ focused }) => useShownInFiles(tabs, focused), {
    initialProps: { focused: false },
  });
  expect(go).not.toHaveBeenCalled();
  rerender({ focused: true });
  expect(go).toHaveBeenCalledExactlyOnceWith(
    { kind: "disk", path: "/a" },
    { select: ["/a/b.txt"], root: true },
  );
  expect(focusItems).toHaveBeenCalledOnce();
  rerender({ focused: false });
  rerender({ focused: true });
  expect(go).toHaveBeenCalledOnce();
});
