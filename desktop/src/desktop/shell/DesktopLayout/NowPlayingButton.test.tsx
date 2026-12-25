import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { workspaceSurfaceFromRoute } from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

type Page = {
  key: string;
  kind: "app" | "web" | "agent";
  id: string;
  appId?: string;
  spaceId?: string;
  startedAt: number;
  media: {
    title?: string;
    artist?: string;
    playing: boolean;
    position?: number;
    duration?: number;
    canPrevious?: boolean;
    canNext?: boolean;
    canSeek?: boolean;
  };
};

const media = vi.hoisted(() => ({
  store: undefined as unknown as {
    setState(state: Record<string, unknown>): void;
  },
  agentTabs: {} as Record<string, { viewId: string; url: string; title: string }>,
  chats: {} as Record<string, { conversationId: string; views: { tabs: string[] }[] }>,
  act: vi.fn(),
  close: vi.fn(),
  mute: vi.fn(),
  follow: vi.fn(() => () => undefined),
}));

vi.mock("@/features/browser", async () => {
  const { create } = await import("zustand");
  const store = create(() => ({
    pages: {} as Record<string, Page>,
    muted: {} as Record<string, boolean>,
    closed: {} as Record<string, boolean>,
  }));
  media.store = store as never;
  return {
    actOnPageMedia: media.act,
    closePageMedia: media.close,
    followPageMedia: media.follow,
    setPageMuted: media.mute,
    SiteIcon: ({ url }: { url: string }) => <img data-testid="site-icon" data-url={url} alt="" />,
    useLivePages: () => ({}),
    useBrowserTabs: (select: (state: { tabs: never[] }) => unknown) => select({ tabs: [] }),
    showTab: vi.fn(),
    usePageMedia: store,
    pageLabel: (url: string, title: string) => title || new URL(url).host,
  };
});
vi.mock("@/features/agents", () => ({
  useAgentBrowser: (select: (state: Record<string, unknown>) => unknown) =>
    select({ tabs: media.agentTabs, chats: media.chats }),
}));
vi.mock("./WorkspaceTabIcon", () => ({ WorkspaceTabIcon: () => <span /> }));

const { NowPlayingButton } = await import("./NowPlayingButton");

function page(key: string, extra: Partial<Page> = {}): Page {
  return {
    key,
    kind: "web",
    id: `view-${key}`,
    startedAt: 1,
    media: { playing: true, duration: 120, position: 3 },
    ...extra,
  };
}

function open(route: string) {
  return useWorkspaceStore.getState().openSurface(workspaceSurfaceFromRoute(route)!);
}

function show() {
  const onOpen = vi.fn();
  render(
    <TooltipProvider>
      <NowPlayingButton onOpen={onOpen} />
    </TooltipProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: /playing/i }));
  return onOpen;
}

beforeEach(() => {
  useWorkspaceStore.getState().reset();
  media.agentTabs = {};
  media.chats = {};
  media.store.setState({ pages: {}, muted: {}, closed: {} });
  for (const fn of [media.act, media.close, media.mute]) fn.mockClear();
});
afterEach(cleanup);

describe("now playing in the top bar", () => {
  it("says so while no page plays", () => {
    show();
    expect(screen.getByRole("button", { name: "Nothing playing" })).toBeTruthy();
    expect(screen.queryByRole("region")).toBeNull();
    expect(media.follow).toHaveBeenCalled();
  });

  it("shows a page's song and controls it", () => {
    const view = open("/agents?agent=scout&conversation=c1");
    media.agentTabs = {
      "scope-song": { viewId: "view-song", url: "https://radio.example", title: "" },
    };
    media.chats = { x: { conversationId: "c1", views: [{ tabs: ["scope-song"] }] } };
    media.store.setState({
      pages: {
        song: page("song", {
          id: "view-song",
          media: {
            title: "Blue in green",
            artist: "Miles Davis",
            playing: true,
            duration: 300,
            canNext: true,
            canSeek: true,
          },
        }),
      },
    });
    const onOpen = show();
    const card = screen.getByRole("region", { name: "Blue in green" });
    fireEvent.click(within(card).getByRole("button", { name: "Pause Blue in green" }));
    expect(media.act).toHaveBeenCalledWith(expect.objectContaining({ key: "song" }), "pause");
    fireEvent.pointerEnter(card);
    fireEvent.click(within(card).getByRole("button", { name: "Next" }));
    expect(media.act).toHaveBeenLastCalledWith(expect.anything(), "nexttrack");
    fireEvent.click(within(card).getByRole("button", { name: "Mute" }));
    expect(media.mute).toHaveBeenCalledWith(expect.anything(), true);
    fireEvent.click(within(card).getByRole("button", { name: "Show radio.example" }));
    expect(onOpen).toHaveBeenCalledWith(expect.objectContaining({ id: view.id }));
    fireEvent.click(within(card).getByRole("button", { name: "Close player" }));
    expect(media.close).toHaveBeenCalled();
    fireEvent.pointerLeave(card);
  });

  it("plays a paused page and finds an app's tab by its Space and app", () => {
    open("/spaces/team/app/beepbox");
    media.store.setState({
      pages: {
        app: page("app", {
          kind: "app",
          appId: "beepbox",
          spaceId: "team",
          media: { title: "Chiptune", playing: false },
        }),
        lost: page("lost", { kind: "app", appId: "nowhere" }),
        loose: page("loose", { id: "unknown-view" }),
      },
    });
    show();
    expect(screen.getAllByRole("region")).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "Play Chiptune" }));
    expect(media.act).toHaveBeenCalledWith(expect.objectContaining({ key: "app" }), "play");
  });

  it("shows an agent's browser tab under the chat it belongs to", () => {
    open("/agents?agent=scout&conversation=c1");
    media.agentTabs = {
      "scope-1": { viewId: "view-agent", url: "https://video.example", title: "Talk" },
    };
    media.chats = { x: { conversationId: "c1", views: [{ tabs: ["scope-1"] }] } };
    media.store.setState({
      pages: { agent: page("agent", { id: "view-agent", media: { playing: true } }) },
    });
    show();
    expect(screen.getByRole("region", { name: "Talk" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Show Talk" })).toBeTruthy();
  });

  it("puts playing pages first, shows three at most and leaves closed ones out", () => {
    media.agentTabs = Object.fromEntries(
      ["a", "b", "c", "d", "e"].map((id) => [
        `scope-${id}`,
        { viewId: `view-${id}`, url: "https://x.example", title: `Tab ${id}` },
      ]),
    );
    media.store.setState({
      pages: Object.fromEntries(
        ["a", "b", "c", "d", "e"].map((id, index) => [
          id,
          page(id, { startedAt: index, media: { playing: id !== "e" && id !== "a" } }),
        ]),
      ),
      closed: { d: true },
    });
    show();
    expect(
      screen.getAllByRole("region").map((region) => region.getAttribute("aria-label")),
    ).toEqual(["Tab c", "Tab b", "Tab e"]);
    act(() => media.store.setState({ muted: { c: true } }));
    fireEvent.click(
      within(screen.getByRole("region", { name: "Tab c" })).getByRole("button", { name: "Unmute" }),
    );
    expect(media.mute).toHaveBeenCalledWith(expect.objectContaining({ key: "c" }), false);
  });
});
