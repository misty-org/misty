import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { agentThreadPath } from "@/features/agents/channel-threads/thread_route";
import {
  allLayoutViews,
  startWorkspaceSides,
  switchSpaceWindow,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
} from "@/features/app-windows";
import { spaceChatPath } from "@/features/spaces/chat/chat_route";
import { useSelfUpdate } from "@/features/updater/self_update";
import { BottomBarOpenContext } from "./bottom_bar_open_context";
import { StatusAttention } from "./StatusAttention";

const thread = (id: string, channel = "agent", space = "team") => ({
  id,
  space_id: space,
  conversation_id: channel,
  title: id,
  last_seq: 2,
  read_seq: 1,
});
const channel = (channelId: string, spaceId = "team") => ({
  place: { spaceId, channelId },
  titles: {} as Record<string, string>,
  threads: [thread(channelId, channelId, spaceId)],
});
const world = vi.hoisted(() => ({
  userSpace: "team",
  channels: {} as Record<string, ReturnType<typeof channel>>,
  readable: true,
  open: vi.fn(),
  check: vi.fn(),
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: { get: () => ({ chatPath: spaceChatPath }) },
}));
vi.mock("@/features/agents", () => ({
  get agentThreadPath() {
    return agentThreadPath;
  },
  useThreadStore: (select: (state: unknown) => unknown) =>
    select({
      channels: world.channels,
      threads: {
        failed: { place: { spaceId: "team", channelId: "agent" }, pending: [{ failed: true }] },
      },
    }),
}));
vi.mock("@/features/spaces", () => ({
  useWindowSpace: () => ({ id: world.userSpace }),
  useSpaceConversationList: (id: string) => ({
    data:
      id === "team"
        ? [
            { id: "agent", kind: "agent", readable: world.readable },
            { id: "archived", kind: "agent", archived_at: "2026-01-01" },
            { id: "closed", kind: "agent", readable: false },
            { id: "human", kind: "text" },
          ]
        : [],
  }),
}));
vi.mock("@/features/updater", async () => ({
  ...(await import("@/features/updater/self_update")),
  ...(await import("@/features/updater/update_progress")),
  checkSelfUpdate: world.check,
}));

const initial = "/spaces/team/docs/edited?mode=view#here";
function Location() {
  const location = useLocation();
  return (
    <output>
      {location.pathname} {location.state?.from}
    </output>
  );
}
function Fixture() {
  return (
    <TooltipProvider>
      <MemoryRouter initialEntries={[initial]}>
        <BottomBarOpenContext.Provider value={world.open}>
          <StatusAttention />
          <Location />
        </BottomBarOpenContext.Provider>
      </MemoryRouter>
    </TooltipProvider>
  );
}
const show = () => render(<Fixture />);
const review = (count: number) =>
  screen.getByRole("button", { name: `Review activity and updates, ${count} pending` });
const workspace = useWorkspaceStore.getState;
let stop: () => void;
beforeEach(() => {
  vi.clearAllMocks();
  world.userSpace = "team";
  world.readable = true;
  world.channels = {};
  world.check.mockResolvedValue(undefined);
  useSelfUpdate.setState(useSelfUpdate.getInitialState(), true);
  workspace().reset();
  switchSpaceWindow("team");
  stop = startWorkspaceSides();
});
afterEach(() => {
  cleanup();
  stop();
  workspace().reset();
  switchSpaceWindow(null);
});

describe("status attention", () => {
  it("limits alerts to unread and failed sends in the current Space’s readable agent channels", () => {
    world.channels = {
      agent: {
        ...channel("agent"),
        titles: { unread: "Review results" },
        threads: [
          thread("unread"),
          { ...thread("failed"), read_seq: 2 },
          { ...thread("seen"), read_seq: 2 },
          thread("wrong-space", "agent", "other"),
          thread("wrong-channel", "closed"),
        ],
      },
      other: channel("agent", "other"),
      closed: channel("closed"),
      human: channel("human"),
      archived: channel("archived"),
      missing: channel("missing"),
    };
    show();
    fireEvent.click(review(2));
    const rows = within(screen.getByRole("dialog")).getAllByRole("button");
    expect(rows).toHaveLength(2);
    expect(within(rows[0]!).getByText("Send failed")).toBeTruthy();
    expect(within(rows[1]!).getByText("Review results")).toBeTruthy();
    expect(within(rows[1]!).getByText("Unread")).toBeTruthy();
    act(() => switchSpaceWindow("other"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("drops an alert immediately after its channel becomes unreadable", () => {
    world.channels = { agent: channel("agent") };
    const ui = show();
    fireEvent.click(review(1));
    world.readable = false;
    ui.rerender(<Fixture />);
    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.queryByText("agent")).toBeNull();
    expect(world.open).not.toHaveBeenCalled();
  });

  it("opens only the matching thread tab without overwriting an editor", () => {
    const id = "test & verify";
    world.channels = { agent: { ...channel("agent"), threads: [thread(id)] } };
    const route = spaceChatPath("team", "conversation=agent&thread=test+%26+verify");
    const existing = workspace().addSurface(workspaceSurfaceFromRoute(route)!);
    const editor = workspace().addSurface(workspaceSurfaceFromRoute("/spaces/team/docs/edited")!);
    workspace().updateViewState(editor.id, { draft: "unsaved" });
    show();
    fireEvent.click(review(1));
    fireEvent.click(screen.getByText(id));
    expect(world.open).toHaveBeenCalledWith(expect.objectContaining({ id: existing.id, route }));
    expect(screen.queryByRole("dialog")).toBeNull();
    const tabs = allLayoutViews(workspace().layout);
    expect(tabs).toHaveLength(2);
    expect(tabs.find((tab) => tab.id === editor.id)?.state).toEqual({ draft: "unsaved" });
  });

  it("refuses a thread jump while a different workspace layout is still visible", () => {
    world.channels = { agent: channel("agent") };
    show();
    fireEvent.click(review(1));
    stop();
    useWorkspaceStore.setState({ side: "other" });
    fireEvent.click(screen.getByText("agent"));
    expect(world.open).not.toHaveBeenCalled();
    expect(allLayoutViews(workspace().layout)).toHaveLength(0);
  });

  it("routes to the updater with a return path and keeps update progress visible without thread access", () => {
    world.userSpace = "other";
    world.channels = { agent: channel("agent") };
    useSelfUpdate.setState({ phase: "downloading", received: 3, total: 4, version: "1.0.0" });
    show();
    expect(review(1).textContent).toBe("75%");
    fireEvent.click(review(1));
    expect(screen.queryByText("Unread")).toBeNull();
    fireEvent.click(screen.getByText("Downloading update"));
    expect(screen.getByRole("status").textContent).toBe(`/update ${initial}`);
    expect(world.open).not.toHaveBeenCalled();
    expect(world.check).not.toHaveBeenCalled();
  });

  it("suppresses missing release feeds and retries failed checks only on click", () => {
    useSelfUpdate.setState({ phase: "failed", error: "Expected valid release JSON" });
    show();
    expect(screen.queryByRole("button")).toBeNull();
    act(() => useSelfUpdate.setState({ error: "Network unavailable" }));
    fireEvent.click(review(1));
    expect(world.check).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText("Retry update check"));
    expect(world.check).toHaveBeenCalledOnce();
    expect(screen.getByRole("status").textContent?.trim()).toBe("/spaces/team/docs/edited");
  });
});
