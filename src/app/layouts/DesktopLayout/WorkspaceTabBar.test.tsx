import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { layoutTabs, workspaceSurfaceFromRoute } from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

const host = vi.hoisted(() => ({
  sources: [] as { page: { key: string; media: { playing: boolean } }; view?: { id: string } }[],
  muted: {} as Record<string, boolean>,
  setMuted: vi.fn(),
}));

vi.mock("@/features/browser", () => ({
  setPageMuted: host.setMuted,
  usePageMedia: (select: (state: { muted: Record<string, boolean> }) => unknown) =>
    select({ muted: host.muted }),
}));
vi.mock("@/features/spaces", () => ({ useAppTabWorkers: () => () => undefined }));
vi.mock("@/features/agents", () => ({ useWebTabWorkers: () => () => undefined }));
vi.mock("./page_media_views", () => ({ usePlayingSources: () => host.sources }));
vi.mock("./NewTabButton", () => ({ NewTabButton: () => null }));
vi.mock("./WorkspaceTabIcon", () => ({ WorkspaceTabIcon: () => null }));
vi.mock("./workspace_surface_loaders", () => ({ preloadWorkspaceSurface: () => undefined }));

const { WorkspaceTabBar } = await import("./WorkspaceTabBar");

function open(route: string) {
  return useWorkspaceStore.getState().addSurface(workspaceSurfaceFromRoute(route)!);
}

function show(captionSlot = false) {
  const handlers = { onOpen: vi.fn(), onClosed: vi.fn() };
  const view = render(
    <TooltipProvider>
      <WorkspaceTabBar gridColumn={2} captionSlot={captionSlot} {...handlers} />
    </TooltipProvider>,
  );
  return { ...handlers, ...view };
}

beforeEach(() => {
  useWorkspaceStore.getState().reset();
  host.sources = [];
  host.muted = {};
  host.setMuted.mockClear();
});
afterEach(cleanup);

describe("the window's tab bar", () => {
  it("lists open pages, selects one and closes another", () => {
    open("/friends");
    open("/agents?agent=scout");
    const { onOpen, onClosed } = show();
    const strip = screen.getByRole("tablist", { name: "Open pages" });
    const tabs = within(strip).getAllByRole("tab");
    expect(tabs.length).toBeGreaterThanOrEqual(2);
    const inactive = tabs.find((tab) => tab.getAttribute("aria-selected") !== "true")!;
    fireEvent.click(inactive);
    expect(onOpen).toHaveBeenCalled();
    const closers = screen.getAllByRole("button", { name: /^Close / });
    fireEvent.click(closers[0]!);
    expect(onClosed).toHaveBeenCalled();
  });

  it("puts a speaker on a tab that plays sound and mutes it", () => {
    const view = open("/friends");
    host.sources = [{ page: { key: "song", media: { playing: true } }, view: { id: view.id } }];
    show();
    fireEvent.click(screen.getByRole("button", { name: /mute/i }));
    expect(host.setMuted).toHaveBeenCalledWith(expect.objectContaining({ key: "song" }), true);
  });

  it("unmutes a tab whose sound is off", () => {
    const view = open("/friends");
    host.sources = [{ page: { key: "song", media: { playing: true } }, view: { id: view.id } }];
    host.muted = { song: true };
    show();
    fireEvent.click(screen.getByRole("button", { name: /unmute/i }));
    expect(host.setMuted).toHaveBeenCalledWith(expect.objectContaining({ key: "song" }), false);
  });

  it("names a tab group from its menu", async () => {
    open("/friends");
    const second = open("/agents?agent=scout");
    const tab = layoutTabs(useWorkspaceStore.getState().layout).find((candidate) =>
      JSON.stringify(candidate.root).includes(second.id),
    )!;
    act(() => useWorkspaceStore.getState().newTabGroup(tab.id));
    show();
    const chip = screen.getByRole("button", { expanded: true, name: /group/i });
    fireEvent.click(chip);
    expect(useWorkspaceStore.getState().layout.groups![0]!.collapsed).toBe(true);
    fireEvent.contextMenu(screen.getByRole("button", { name: /folded/ }));
    fireEvent.click(await screen.findByRole("menuitem", { name: /Name group/ }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "Research" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await act(async () => undefined);
    expect(useWorkspaceStore.getState().layout.groups![0]!.title).toBe("Research");
  });

  it("keeps a slot for Windows' caption buttons when asked", () => {
    const { container } = show(true);
    expect(container.querySelector("#misty-windows-caption-slot")).not.toBeNull();
  });
});
