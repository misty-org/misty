import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { useCollapsedSections } from "./collapsed_sections";

type Dm = {
  id: string;
  kind: "direct" | "group";
  name?: string;
  members: { user_id: string; username: string }[];
  unread_count: number;
  last_message_at?: string;
  updated_at: string;
};

const direct = vi.hoisted(() => ({
  dms: {
    data: [] as Dm[] | undefined,
    error: null as Error | null,
    loading: false,
    reload: vi.fn(),
  },
  local: {
    closed: {} as Record<string, string>,
    closedAgents: {},
    names: {} as Record<string, string>,
  },
  closeDm: vi.fn(),
  closeAgentDm: vi.fn(),
  reopenAgentDm: vi.fn(),
  renameDm: vi.fn(),
  renameGroupDm: vi.fn(async () => undefined),
  leaveDm: vi.fn(async () => undefined),
  deleteDm: vi.fn(async () => undefined),
  reloadDms: vi.fn(async () => undefined),
  pictureOpen: vi.fn(),
  opened: [] as string[],
}));

vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));

vi.mock("@/features/direct", () => {
  const others = (dm: Dm, me?: string) => dm.members.filter((member) => member.user_id !== me);
  const membersName = (dm: Dm, me?: string) =>
    others(dm, me)
      .map((member) => member.username)
      .join(", ") || "Just you";
  return {
    agentDmClosed: (id: string) =>
      Boolean((direct.local.closedAgents as Record<string, string>)[id]),
    closeAgentDm: direct.closeAgentDm,
    closeDm: direct.closeDm,
    directApi: { leaveDm: direct.leaveDm, deleteDm: direct.deleteDm },
    dmClosed: (dm: Dm) => Boolean(direct.local.closed[dm.id]),
    dmMembersName: membersName,
    dmName: (dm: Dm, me?: string) =>
      dm.kind === "group"
        ? dm.name || membersName(dm, me)
        : direct.local.names[dm.id] || membersName(dm, me),
    dmOthers: others,
    dmPath: (id: string) => `/dms/${id}`,
    friendsRoute: "/friends",
    GroupFace: () => <span />,
    reloadDms: direct.reloadDms,
    reopenAgentDm: direct.reopenAgentDm,
    renameDm: direct.renameDm,
    renameGroupDm: direct.renameGroupDm,
    useDmListUpdates: () => undefined,
    useDmLocal: Object.assign(
      (select: (state: { value: typeof direct.local }) => unknown) =>
        select({ value: direct.local }),
      { getState: () => ({ load: async () => undefined }) },
    ),
    useDms: () => direct.dms,
    usePresence: () => "online",
  };
});

vi.mock("@/features/spaces", () => ({
  ChatAvatar: ({ name }: { name: string }) => <span data-face={name} />,
  useGroupPictureEditor: () => ({ open: direct.pictureOpen, dialog: null }),
  useMemberPicture: () => null,
}));

vi.mock("./space_navigation", () => ({
  openWorkspaceRoute: (route: string) => direct.opened.push(route),
}));

const { PersonalSections } = await import("./PersonalSections");

const dm = (id: string, extra: Partial<Dm> = {}): Dm => ({
  id,
  kind: "direct",
  members: [
    { user_id: "me", username: "Me" },
    { user_id: `u-${id}`, username: `Person ${id}` },
  ],
  unread_count: 0,
  updated_at: "2026-11-01T00:00:00Z",
  ...extra,
});

function show(route = "/friends", extra: Partial<Parameters<typeof PersonalSections>[0]> = {}) {
  return render(
    <TooltipProvider>
      <PersonalSections route={route} onOpen={vi.fn()} {...extra} />
    </TooltipProvider>,
  );
}

const row = (name: RegExp) => screen.getByRole("button", { name });

async function rightClick(name: RegExp) {
  fireEvent.contextMenu(row(name));
  return screen.findByRole("menu");
}

beforeEach(() => {
  direct.dms = { data: [], error: null, loading: false, reload: vi.fn() };
  direct.local = { closed: {}, closedAgents: {}, names: {} };
  direct.opened.length = 0;
  for (const value of Object.values(direct))
    if (typeof value === "function" && "mockClear" in value) value.mockClear();
  useCollapsedSections.setState({ value: [] } as never);
  useMessageNotices.setState({
    value: { direct: true, spaces: "mentions", sound: true, badge: true, muted: [] },
  });
});
afterEach(cleanup);

describe("Direct Messages in the sidebar", () => {
  it("lists conversations, newest first, with unread counts, leaving closed ones out", () => {
    direct.dms.data = [
      dm("old", { last_message_at: "2026-11-02T00:00:00Z", unread_count: 3 }),
      dm("new", { last_message_at: "2026-11-20T00:00:00Z" }),
      dm("shut", { last_message_at: "2026-11-25T00:00:00Z" }),
      dm("quiet", { last_message_at: "2026-11-10T00:00:00Z", unread_count: 9 }),
    ];
    direct.local.closed = { shut: "2026-11-26" };
    useMessageNotices.setState({
      value: { direct: true, spaces: "mentions", sound: true, badge: true, muted: ["quiet"] },
    });
    show();
    const names = within(screen.getByRole("region", { name: "Direct Messages" }))
      .getAllByRole("button")
      .map((button) => button.textContent)
      .filter((text) => text?.startsWith("Person"));
    expect(names.map((text) => text!.replace(/\d+ unread|\d+$/, ""))).toEqual([
      "Person new",
      "Person quiet",
      "Person old",
    ]);
    expect(screen.getByLabelText("3 unread")).toBeTruthy();
    expect(screen.queryByLabelText("9 unread")).toBeNull();
  });

  it("opens a conversation and starts a new one from Friends", () => {
    direct.dms.data = [dm("a")];
    show();
    fireEvent.click(row(/Person a/));
    expect(direct.opened).toEqual(["/dms/a"]);
    fireEvent.click(screen.getByRole("button", { name: "New direct message" }));
    expect(direct.opened).toEqual(["/dms/a", "/friends"]);
  });

  it("closes the open conversation and goes to Friends", () => {
    direct.dms.data = [dm("a")];
    show("/dms/a");
    fireEvent.click(screen.getByRole("button", { name: "Close conversation" }));
    expect(direct.closeDm).toHaveBeenCalledWith("a");
    expect(direct.opened).toEqual(["/friends"]);
  });

  it("folds the section away", () => {
    direct.dms.data = [dm("a")];
    useCollapsedSections.setState({ value: ["dms"] } as never);
    show();
    expect(screen.queryByText("Person a")).toBeNull();
  });

  it("shows placeholder rows while loading and a retry when loading fails", () => {
    direct.dms = { data: undefined, error: null, loading: true, reload: vi.fn() };
    const { container } = show();
    expect(container.querySelectorAll('[aria-hidden="true"]').length).toBeGreaterThan(0);
    cleanup();
    direct.dms = { data: undefined, error: new Error("offline"), loading: false, reload: vi.fn() };
    show();
    expect(screen.getByText("Direct messages couldn't load")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(direct.dms.reload).toHaveBeenCalledWith({ force: true });
  });

  it("mixes agents in by their last activity and reopens the open agent's conversation", () => {
    direct.dms.data = [dm("a", { last_message_at: "2026-11-10T00:00:00Z" })];
    direct.local.closedAgents = { gone: "x" };
    const renderAgent = vi.fn((agent: { id: string; name: string }, onClose: () => void) => (
      <button type="button" onClick={onClose}>
        {agent.name}
      </button>
    ));
    show("/agents?agent=scout", {
      mixedAgents: [
        { agent: { id: "scout", name: "Scout" } as never, at: "2026-11-20T00:00:00Z" },
        { agent: { id: "gone", name: "Gone" } as never, at: "2026-11-05T00:00:00Z" },
      ],
      renderAgent: renderAgent as never,
      agents: <span>More agents</span>,
    });
    expect(direct.reopenAgentDm).toHaveBeenCalledWith("scout");
    expect(screen.queryByText("Gone")).toBeNull();
    expect(screen.getByText("More agents")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Scout" }));
    expect(direct.closeAgentDm).toHaveBeenCalledWith("scout");
    expect(direct.opened).toEqual(["/friends"]);
  });
});

describe("a conversation's menu", () => {
  it("renames a one-to-one conversation, and puts their names back", async () => {
    direct.dms.data = [dm("a")];
    show();
    fireEvent.click(within(await rightClick(/Person a/)).getByRole("menuitem", { name: /Rename/ }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "Bestie" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await act(async () => undefined);
    expect(direct.renameDm).toHaveBeenCalledWith("a", "Bestie");
    cleanup();
    direct.local.names = { a: "Bestie" };
    show();
    fireEvent.click(
      within(await rightClick(/Bestie/)).getByRole("menuitem", { name: /Use their names/ }),
    );
    expect(direct.renameDm).toHaveBeenCalledWith("a", "");
  });

  it("deletes a one-to-one conversation after asking", async () => {
    direct.dms.data = [dm("a")];
    show("/dms/a");
    fireEvent.click(
      within(await rightClick(/Person a/)).getByRole("menuitem", { name: /Delete conversation/ }),
    );
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await act(async () => undefined);
    expect(direct.deleteDm).toHaveBeenCalledWith("a");
    expect(direct.opened).toEqual(["/friends"]);
    expect(direct.reloadDms).toHaveBeenCalled();
  });

  it("closes a conversation from its menu", async () => {
    direct.dms.data = [dm("a")];
    show();
    fireEvent.click(
      within(await rightClick(/Person a/)).getByRole("menuitem", { name: /Close conversation/ }),
    );
    expect(direct.closeDm).toHaveBeenCalledWith("a");
  });

  it("renames a group, changes its picture and leaves it", async () => {
    const group = dm("g", {
      kind: "group",
      name: "Crew",
      members: [
        { user_id: "me", username: "Me" },
        { user_id: "u1", username: "Ana" },
        { user_id: "u2", username: "Bo" },
      ],
    });
    direct.dms.data = [group];
    show();
    fireEvent.click(
      within(await rightClick(/Crew/)).getByRole("menuitem", { name: /Change picture/ }),
    );
    expect(direct.pictureOpen).toHaveBeenCalled();
    fireEvent.click(within(await rightClick(/Crew/)).getByRole("menuitem", { name: /Rename/ }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "Ana, Bo" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await act(async () => undefined);
    expect(direct.renameGroupDm).toHaveBeenCalledWith("g", "");
    fireEvent.click(
      within(await rightClick(/Crew/)).getByRole("menuitem", { name: /Leave group/ }),
    );
    const leave = await screen.findByRole("alertdialog");
    fireEvent.click(within(leave).getByRole("button", { name: "Leave" }));
    await act(async () => undefined);
    expect(direct.leaveDm).toHaveBeenCalledWith("g");
  });
});
