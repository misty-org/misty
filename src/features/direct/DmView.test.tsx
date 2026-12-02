import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as SpacesModule from "@/features/spaces";
import type * as DirectDataModule from "./direct_data";

const navigate = vi.hoisted(() => vi.fn());
vi.mock("react-router-dom", async (original) => ({
  ...(await original<object>()),
  useNavigate: () => navigate,
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  useWorkspaceViewTitle: vi.fn(),
}));
const chat = vi.hoisted(() => ({
  bar: undefined as
    undefined | { calls?: { disabled: boolean; start(video: boolean): void }; more: ReactNode },
  sendMessage: vi.fn(() => Promise.resolve()),
  loadMembers: vi.fn(() => Promise.resolve()),
}));
vi.mock("@/features/spaces", async (original) => {
  const actual = await original<typeof SpacesModule>();
  return {
    ...actual,
    useMemberPicture: () => null,
    useSpacePicture: () => null,
    useChatBar: (options: NonNullable<typeof chat.bar>) => {
      chat.bar = options;
      return { searchedText: "", closeSearch: vi.fn(), actions: null, search: null };
    },
    SpaceChat: ({
      spaceName,
      dm,
      stage,
    }: {
      spaceName: string;
      dm: Record<string, ReactNode>;
      stage?: ReactNode;
    }) => (
      <div>
        <p data-testid="chat-name">{spaceName}</p>
        <section aria-label="welcome">{dm.welcome}</section>
        <section aria-label="side">{dm.members}</section>
        {dm.notice}
        {dm.footer}
        {stage}
      </div>
    ),
  };
});
vi.mock("./calls/CallView", () => ({ CallStageView: () => <div>Call stage</div> }));
vi.mock("./calls/agent_call_store", () => ({ useAnyCall: () => false }));
vi.mock("./calls/call_store", async (original) => ({
  ...(await original<object>()),
  useCallsAvailable: () => true,
}));
vi.mock("./api", () => ({
  directAPI: {
    dm: vi.fn(),
    deleteDm: vi.fn(),
    unfriend: vi.fn(),
    block: vi.fn(),
    leaveDm: vi.fn(),
    sendFriendRequest: vi.fn(),
    openDm: vi.fn(),
    personBanner: vi.fn(),
    callConfig: vi.fn(() => new Promise(() => undefined)),
    addDmMembers: vi.fn(),
    createGroupDm: vi.fn(),
  },
}));
const data = vi.hoisted(() => ({
  dms: { data: [] as unknown[], loading: false },
  friends: { data: undefined as unknown, loading: false },
  reloadDms: vi.fn(() => Promise.resolve()),
  reloadFriends: vi.fn(() => Promise.resolve()),
  updateDms: vi.fn(),
  shared: { data: [] as unknown[], error: undefined as unknown, reload: vi.fn() },
  mutual: { data: [] as unknown[], error: undefined as unknown, reload: vi.fn() },
}));
vi.mock("./direct_data", async (original) => {
  const actual = await original<typeof DirectDataModule>();
  return {
    dmName: actual.dmName,
    dmOthers: actual.dmOthers,
    dmPath: actual.dmPath,
    friendsRoute: actual.friendsRoute,
    useDms: () => data.dms,
    useFriends: () => data.friends,
    reloadDms: data.reloadDms,
    reloadFriends: data.reloadFriends,
    updateDms: data.updateDms,
    useSharedSpaces: () => data.shared,
    useMutualFriends: () => data.mutual,
  };
});

import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  NoticeViewport,
  TooltipProvider,
} from "@misty/ui";
import { useSpacesStore } from "@/features/spaces";
import { directAPI, type DirectConversation, type Person } from "./api";
import { useDirectAccount } from "./direct_account";
import { DmView } from "./DmView";
import { useCallStore } from "./calls/call_store";
import { useMissedCalls } from "./calls/missed_calls";
import { useDmLocal } from "./dm_local";

const api = vi.mocked(directAPI);

const person = (user_id: string, username: string, since = "2026-11-01T00:00:00Z"): Person => ({
  user_id,
  username,
  avatar_version: 0,
  since,
});

const me = person("me", "Me");
const ana = person("ana", "Ana");
const ben = person("ben", "Ben");

function conversation(more: Partial<DirectConversation> = {}): DirectConversation {
  return {
    id: "dm_1",
    kind: "direct",
    members: [me, ana],
    unread_count: 2,
    read_only: false,
    created_at: "2026-11-01T00:00:00Z",
    updated_at: "2026-11-01T00:00:00Z",
    ...more,
  };
}

function show(dmId = "dm_1") {
  render(
    <TooltipProvider>
      <DmView tab={{ id: "tab_1" } as never} dmId={dmId} />
      <NoticeViewport />
    </TooltipProvider>,
  );
}

function moreMenu() {
  render(
    <DropdownMenu open>
      <DropdownMenuTrigger>More</DropdownMenuTrigger>
      <DropdownMenuContent>{chat.bar?.more}</DropdownMenuContent>
    </DropdownMenu>,
  );
  return screen.getByRole("menu");
}

beforeEach(() => {
  navigate.mockReset();
  for (const fn of Object.values(api)) if (fn !== api.callConfig) fn.mockReset();
  api.personBanner.mockResolvedValue(new Blob([]));
  data.dms = { data: [conversation()], loading: false };
  data.friends = {
    data: { friends: [ana], incoming: [], outgoing: [], blocked: [] },
    loading: false,
  };
  data.shared = { data: [], error: undefined, reload: vi.fn() };
  data.mutual = { data: [], error: undefined, reload: vi.fn() };
  data.updateDms.mockClear();
  data.reloadDms.mockClear();
  useDirectAccount.setState({ userId: "me" });
  useSpacesStore.setState({
    loadMembers: chat.loadMembers,
    sendMessage: chat.sendMessage,
    messagesBySpace: {},
  } as never);
});

afterEach(() => {
  cleanup();
  useDirectAccount.setState({ userId: undefined });
  useMissedCalls.setState({ byDm: {} });
  useDmLocal.getState().set({ names: {}, closed: {}, closedAgents: {} });
});

describe("a one-to-one conversation", () => {
  it("names it after the other person, marks it read and shows their profile", () => {
    show();
    expect(screen.getByTestId("chat-name").textContent).toBe("Ana");
    expect(chat.loadMembers).toHaveBeenCalledWith("dm_1");
    const update = data.updateDms.mock.calls[0]![0] as (
      current: DirectConversation[],
    ) => DirectConversation[];
    expect(update([conversation(), conversation({ id: "dm_2" })])).toEqual([
      conversation({ unread_count: 0 }),
      conversation({ id: "dm_2" }),
    ]);
    const side = screen.getByRole("region", { name: "side" });
    expect(within(side).getByText("Friends since")).toBeTruthy();
    expect(within(side).getAllByText("None yet")).toHaveLength(2);
  });

  it("waves hello while nothing has been said", async () => {
    show();
    fireEvent.click(screen.getByRole("button", { name: "Wave to Ana" }));
    await waitFor(() => expect(chat.sendMessage).toHaveBeenCalledWith("dm_1", "👋"));
  });

  it("says when the wave didn't go", async () => {
    chat.sendMessage.mockRejectedValueOnce(new Error("offline"));
    show();
    fireEvent.click(screen.getByRole("button", { name: "Wave to Ana" }));
    expect(await screen.findByText("Your wave wasn't sent. Try again.")).toBeTruthy();
  });

  it("starts a call from the bar", () => {
    const start = vi.fn(() => Promise.resolve());
    useCallStore.setState({ start });
    show();
    chat.bar?.calls?.start(true);
    expect(start).toHaveBeenCalledWith("dm_1", true);
  });

  it("deletes the conversation after confirming and goes to Friends", async () => {
    api.deleteDm.mockResolvedValue(undefined);
    show();
    fireEvent.click(within(moreMenu()).getByText("Delete conversation"));
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith("/friends"));
    expect(api.deleteDm).toHaveBeenCalledWith("dm_1");
  });

  it("shows a missed call until it's dismissed", () => {
    useMissedCalls.setState({
      byDm: { dm_1: { from: "ana", video: true, at: Date.parse("2026-11-30T09:05:00Z") } },
    });
    show();
    expect(screen.getByText(/^Missed video call from Ana at/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(/^Missed video call/)).toBeNull();
  });

  it("shows the call stage while this conversation's call is on", () => {
    useCallStore.setState({
      active: {
        place: { kind: "dm", dmId: "dm_1" },
        room: "dm:dm_1",
        video: false,
        key: new Uint8Array(32),
        state: "live",
        caller: true,
        answered: true,
      },
    });
    show();
    expect(screen.getByText("Call stage")).toBeTruthy();
    useCallStore.setState({ active: null });
  });
});

describe("a read-only conversation", () => {
  it("offers to send a friend request instead of messaging", async () => {
    data.dms = { data: [conversation({ read_only: true })], loading: false };
    api.sendFriendRequest.mockResolvedValue(undefined);
    show();
    expect(screen.getByText("You can message Ana again once you're friends.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Wave to Ana" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Add friend" }));
    await waitFor(() => expect(api.sendFriendRequest).toHaveBeenCalledWith("Ana"));
    expect(await screen.findByText("Friend request sent")).toBeTruthy();
  });

  it("says why the request couldn't be sent", async () => {
    data.dms = { data: [conversation({ read_only: true })], loading: false };
    api.sendFriendRequest.mockRejectedValue(new Error("They don't take requests"));
    show();
    fireEvent.click(screen.getByRole("button", { name: "Add friend" }));
    expect(await screen.findByText("They don't take requests")).toBeTruthy();
  });
});

describe("a group conversation", () => {
  const group = () =>
    conversation({ id: "group_1", kind: "group", members: [me, ana, ben], name: "" });

  it("is named after its people, lists them and lets me leave", async () => {
    data.dms = { data: [group()], loading: false };
    api.leaveDm.mockResolvedValue(undefined);
    show("group_1");
    expect(screen.getByTestId("chat-name").textContent).toBe("Ana, Ben");
    const side = screen.getByRole("region", { name: "side" });
    expect(within(side).getByText("Me (you)")).toBeTruthy();
    fireEvent.click(within(moreMenu()).getByText("Leave group"));
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Leave" }));
    await waitFor(() => expect(api.leaveDm).toHaveBeenCalledWith("group_1"));
    expect(navigate).toHaveBeenCalledWith("/friends");
  });

  it("opens a member's own conversation from the member list", async () => {
    data.dms = { data: [group()], loading: false };
    api.openDm.mockResolvedValue(conversation({ id: "dm_ben" }));
    show("group_1");
    fireEvent.click(within(screen.getByRole("region", { name: "side" })).getByText("Ben"));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith("/dms/dm_ben"));
  });

  it("opens Add people from the menu", async () => {
    data.dms = { data: [group()], loading: false };
    show("group_1");
    fireEvent.click(within(moreMenu()).getByText("Add people"));
    expect(await screen.findByRole("dialog", { name: "Add people" })).toBeTruthy();
  });
});

describe("a conversation that isn't listed", () => {
  it("fetches it on its own", async () => {
    data.dms = { data: [], loading: false };
    api.dm.mockResolvedValue(conversation({ id: "dm_9", members: [me, ben] }));
    show("dm_9");
    expect((await screen.findByTestId("chat-name")).textContent).toBe("Ben");
  });

  it("says when it couldn't be opened, and tries again", async () => {
    data.dms = { data: [], loading: false };
    api.dm.mockRejectedValueOnce(new Error("Not found"));
    api.dm.mockResolvedValueOnce(conversation({ id: "dm_9", members: [me, ben] }));
    show("dm_9");
    expect(await screen.findByText("This conversation couldn't be opened")).toBeTruthy();
    expect(screen.getByText("Not found")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect((await screen.findByTestId("chat-name")).textContent).toBe("Ben");
  });
});
