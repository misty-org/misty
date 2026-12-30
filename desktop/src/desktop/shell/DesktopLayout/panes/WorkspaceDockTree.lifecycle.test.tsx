import { setWorkspaceFileDirty } from "@/features/app-windows/recovery/unsaved_changes";
import { createDockLeaf, insertDockSplit, type WorkspaceView } from "@/features/app-windows";
import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { WorkspaceDockTree } from "./WorkspaceDockTree";

vi.mock("@/native/invoke", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("./WorkspaceSurface", () => ({
  EmptyWorkspacePane: () => <div data-empty-pane />,
  WorkspaceSurface: (props: { tab: WorkspaceView; active: boolean }) => (
    <output data-workspace-surface={props.tab.id} data-active={String(props.active)} />
  ),
}));

afterEach(cleanup);

describe("WorkspaceDockTree tab lifecycle", () => {
  const props = {
    lastUsedViewByGroup: {},
    onOpen: vi.fn(),
    onClose: vi.fn(),
    onMoveView: vi.fn(() => true),
    onDockView: vi.fn(() => true),
    onSplitPane: vi.fn(() => null),
    onClosePane: vi.fn(),
    onResizeSplit: vi.fn(),
  };
  const surfaceIn = (container: HTMLElement) => (id: string) =>
    container.querySelector(`[data-workspace-surface="${id}"]`);

  it("keeps the shown tab mounted wherever its pane moves", () => {
    const files = tab("files", "/spaces/family/files");
    const pane = createDockLeaf([files, tab("chat", "/spaces/family/chat")]);
    pane.activeViewId = files.id;
    const shown = { ...props, focusedPaneId: pane.id };
    const view = render(<WorkspaceDockTree {...shown} node={pane} />);
    const surface = surfaceIn(view.container);
    const filesElement = surface(files.id);
    expect(filesElement).not.toBeNull();

    const otherPane = createDockLeaf([]);
    const split = insertDockSplit(pane, pane.id, otherPane, "right");
    if (split.type !== "split") throw new Error("Expected split");
    for (const node of [
      split,
      { ...split, first: split.second, second: split.first },
      insertDockSplit(otherPane, otherPane.id, pane, "down"),
      pane,
    ]) {
      view.rerender(<WorkspaceDockTree {...shown} node={node} />);
      expect(surface(files.id)).toBe(filesElement);
    }
  });

  it("runs only the shown tab, and keeps a hidden one while it has unsaved changes", () => {
    const files = tab("files", "/spaces/family/files");
    const chat = tab("chat", "/spaces/family/chat");
    const pane = { ...createDockLeaf([files, chat]), activeViewId: files.id };
    const shown = { ...props, focusedPaneId: pane.id };
    const view = render(<WorkspaceDockTree {...shown} node={pane} />);
    const surface = surfaceIn(view.container);
    const filesElement = surface(files.id);
    expect(surface(chat.id)).toBeNull();

    setWorkspaceFileDirty("notes.md", files.id, true);
    view.rerender(<WorkspaceDockTree {...shown} node={{ ...pane, activeViewId: chat.id }} />);
    expect(surface(files.id)).toBe(filesElement);
    expect(filesElement?.closest('[aria-hidden="true"]')).not.toBeNull();
    expect(surface(chat.id)?.closest('[aria-hidden="false"]')).not.toBeNull();

    setWorkspaceFileDirty("notes.md", files.id, false);
    view.rerender(<WorkspaceDockTree {...shown} node={{ ...pane, activeViewId: chat.id }} />);
    expect(surface(files.id)).toBeNull();
  });
});

function tab(tool: "files" | "chat", route: string): WorkspaceView {
  return {
    id: `tab-${tool}`,
    surfaceId: "space",
    groupKey: `space:family:${tool}`,
    instanceKey: `family:${tool}`,
    title: tool === "files" ? "Files" : "Chat",
    route,
    sidebarVisible: true,
    state: {},
    createdAt: 1,
    lastFocusedAt: 1,
  };
}
