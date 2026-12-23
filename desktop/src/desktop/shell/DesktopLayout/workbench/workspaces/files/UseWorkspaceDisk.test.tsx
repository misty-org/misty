import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useWorkspaceDisk } from "./use_workspace_disk";
import type { EditorOwner } from "./workspace_drafts";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));
vi.mock("@/features/app-windows", () => ({
  setWorkspaceFileDirty: vi.fn(),
  useWorkspaceViewFocused: () => true,
}));
vi.mock("@/features/agents/project_repository", () => ({
  isChatEditorDirty: () => false,
  hasPendingChatEditsIn: () => false,
}));

const owner: EditorOwner = {
  account: "me",
  scope: "window",
  workspaceId: "workspace",
  viewId: "view",
  root: "/w",
};
const reads = () => invoke.mock.calls.filter(([command]) => command === "project_read_file").length;

beforeEach(() => {
  invoke
    .mockReset()
    .mockImplementation(async (command: string) =>
      command === "project_read_file"
        ? { kind: "text", text: "x", size: 1, mtimeMs: 0, truncated: false }
        : undefined,
    );
});
afterEach(cleanup);

it("reads the file once, however often the callback that hears about it changes", async () => {
  const first = vi.fn();
  const { rerender, result } = renderHook(({ onRead }) => useWorkspaceDisk(owner, "a.ts", onRead), {
    initialProps: { onRead: first as (path: string) => void },
  });
  await act(async () => {});
  expect(first).toHaveBeenCalledWith("a.ts");
  const { snapshot } = result.current;
  for (let i = 0; i < 5; i++) rerender({ onRead: vi.fn() });
  await act(async () => {});
  expect(reads()).toBe(1);
  expect(result.current.snapshot).toBe(snapshot);
});
