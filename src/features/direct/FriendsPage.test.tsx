import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const navigate = vi.hoisted(() => vi.fn());
vi.mock("react-router-dom", async (original) => ({
  ...(await original<object>()),
  useNavigate: () => navigate,
}));
vi.mock("@/features/agents", async (original) => ({
  ...(await original<object>()),
  AgentPersonRows: ({ agents }: { agents: { id: string; name: string }[] }) =>
    agents.map((agent) => <div key={agent.id}>{agent.name}</div>),
  NewAgentButton: () => null,
  useListedAgents: () => [],
}));
const tours = vi.hoisted(() => ({
  startTour: vi.fn(),
  state: { loaded: true, seen: [] as string[] },
}));
vi.mock("@/features/onboarding", () => {
  const useTours = Object.assign(
    (select: (state: typeof tours.state) => unknown) => select(tours.state),
    { getState: () => tours.state },
  );
  return { startTour: tours.startTour, useTours };
});
vi.mock("@/features/spaces", async (original) => ({
  ...(await original<object>()),
  watchVoicePresence: () => () => undefined,
  useMemberPicture: () => null,
  useSpaceConversations: () => ({ conversations: [] }),
}));
vi.mock("./calls/voice_channels", () => ({ joinVoiceChannel: vi.fn() }));
vi.mock("./calls/agent_call_store", () => ({ useAnyCall: () => false }));
vi.mock("./calls/call_store", async (original) => ({
  ...(await original<object>()),
  useCallsAvailable: () => true,
}));
vi.mock("./api", () => ({
  directAPI: {
    openDm: vi.fn(),
    unfriend: vi.fn(),
    block: vi.fn(),
    unblock: vi.fn(),
    acceptFriendRequest: vi.fn(),
    removeFriendRequest: vi.fn(),
    clearIncomingRequests: vi.fn(),
    sendFriendRequest: vi.fn(),
    personBanner: vi.fn(),
    createGroupDm: vi.fn(),
    addDmMembers: vi.fn(),
  },
}));
const data = vi.hoisted(() => ({
  friends: { data: undefined as unknown, loading: false },
  reloadFriends: vi.fn(() => Promise.resolve()),
  reloadDms: vi.fn(() => Promise.resolve()),
}));
vi.mock("./direct_data", () => ({
  useFriends: () => data.friends,
  reloadFriends: data.reloadFriends,
  reloadDms: data.reloadDms,
  dmPath: (id: string) => `/dms/${id}`,
  useSharedSpaces: () => ({ data: [], reload: vi.fn() }),
  useMutualFriends: () => ({ data: [], reload: vi.fn() }),
}));

import { NoticeViewport, TooltipProvider } from "@misty/ui";
import { directAPI, type DirectConversation, type Person } from "./api";
import { FriendsPage } from "./FriendsPage";
import { useStatusStore } from "./status_store";
import { useCallStore } from "./calls/call_store";

const api = vi.mocked(directAPI);

const person = (user_id: string, username: string): Person => ({
  user_id,
  username,
  avatar_version: 0,
  since: "2026-11-01T00:00:00Z",
});

const ana = person("ana", "Ana");
const ben = person("ben", "Ben");
const cy = person("cy", "Cy");
const dee = person("dee", "Dee");
const eve = person("eve", "Eve");

function setFriends(
  more: Partial<Record<"friends" | "incoming" | "outgoing" | "blocked", Person[]>>,
) {
  data.friends = {
    data: { friends: [], incoming: [], outgoing: [], blocked: [], ...more },
    loading: false,
  };
}

function show() {
  render(
    <TooltipProvider>
      <FriendsPage />
      <NoticeViewport />
    </TooltipProvider>,
  );
}

const section = (name: string) => screen.getByRole("region", { name });

beforeEach(() => {
  navigate.mockReset();
  for (const fn of Object.values(api)) fn.mockReset();
  api.personBanner.mockResolvedValue(new Blob([]));
  data.reloadFriends.mockClear();
  data.reloadDms.mockClear();
  tours.startTour.mockClear();
  setFriends({ friends: [ana, ben], incoming: [cy], outgoing: [dee], blocked: [eve] });
  useStatusStore.setState({
    byUser: { ana: { user_id: "ana", status: "online", custom_text: "Drawing" } },
  });
});

afterEach(() => {
  cleanup();
  useStatusStore.setState({ byUser: {} });
});

describe("friends page", () => {
  it("groups people into requests, online, offline and blocked", () => {
    show();
    expect(within(section("Requests")).getByText("Wants to be your friend")).toBeTruthy();
    expect(within(section("Requests")).getByText("You sent a request")).toBeTruthy();
    expect(within(section("Online")).getByText("Drawing")).toBeTruthy();
    expect(within(section("Offline")).getByText("Ben")).toBeTruthy();
    expect(within(section("Blocked")).getByText("Eve")).toBeTruthy();
    expect(tours.startTour).toHaveBeenCalledWith("agents");
  });

  it("accepts, ignores and cancels requests, then reloads", async () => {
    api.acceptFriendRequest.mockResolvedValue(undefined);
    api.removeFriendRequest.mockResolvedValue(undefined);
    show();
    fireEvent.click(screen.getByRole("button", { name: "Accept" }));
    await waitFor(() => expect(api.acceptFriendRequest).toHaveBeenCalledWith("cy"));
    await waitFor(() => expect(data.reloadFriends).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("button", { name: "Ignore" }));
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(api.removeFriendRequest).toHaveBeenCalledTimes(2));
    expect(api.removeFriendRequest).toHaveBeenCalledWith("cy");
    expect(api.removeFriendRequest).toHaveBeenCalledWith("dee");
  });

  it("clears all incoming requests and unblocks someone", async () => {
    api.clearIncomingRequests.mockResolvedValue(undefined);
    api.unblock.mockResolvedValue(undefined);
    show();
    fireEvent.click(screen.getByRole("button", { name: "Clear all" }));
    fireEvent.click(screen.getByRole("button", { name: "Unblock" }));
    await waitFor(() => expect(api.clearIncomingRequests).toHaveBeenCalled());
    await waitFor(() => expect(api.unblock).toHaveBeenCalledWith("eve"));
  });

  it("says when accepting fails", async () => {
    api.acceptFriendRequest.mockRejectedValue(new Error("Request expired"));
    show();
    fireEvent.click(screen.getByRole("button", { name: "Accept" }));
    expect(await screen.findByText("Request expired")).toBeTruthy();
  });

  it("opens a conversation from a friend's row", async () => {
    api.openDm.mockResolvedValue({ id: "dm_7" } as DirectConversation);
    show();
    fireEvent.click(within(section("Offline")).getByRole("button", { name: "Message" }));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith("/dms/dm_7"));
    expect(api.openDm).toHaveBeenCalledWith("ben");
    expect(data.reloadDms).toHaveBeenCalled();
  });

  it("starts a call from a friend's row", async () => {
    const start = vi.fn(() => Promise.resolve());
    useCallStore.setState({ start });
    api.openDm.mockResolvedValue({ id: "dm_7" } as DirectConversation);
    show();
    fireEvent.click(within(section("Online")).getByRole("button", { name: "Call" }));
    await waitFor(() => expect(start).toHaveBeenCalledWith("dm_7", false));
    expect(navigate).toHaveBeenCalledWith("/dms/dm_7");
  });

  it("says when a conversation couldn't be opened", async () => {
    api.openDm.mockRejectedValue("nope");
    show();
    fireEvent.click(within(section("Offline")).getByRole("button", { name: "Message" }));
    expect(await screen.findByText("The conversation couldn't be opened.")).toBeTruthy();
  });

  it("filters friends by name and says when none match", () => {
    show();
    const search = screen.getByRole("searchbox", { name: "Search friends" });
    fireEvent.change(search, { target: { value: "be" } });
    expect(within(section("Online")).queryByText("Drawing")).toBeNull();
    expect(within(section("Offline")).getByText("Ben")).toBeTruthy();
    fireEvent.change(search, { target: { value: "zed" } });
    expect(screen.getByText("No friends match")).toBeTruthy();
  });

  it("sends a friend request from Add friend", async () => {
    api.sendFriendRequest.mockResolvedValue(undefined);
    show();
    fireEvent.click(screen.getByRole("button", { name: "Add friend" }));
    const field = await screen.findByRole("textbox", { name: "Username" });
    fireEvent.change(field, { target: { value: "  zoe " } });
    fireEvent.click(screen.getByRole("button", { name: "Send request" }));
    await waitFor(() => expect(api.sendFriendRequest).toHaveBeenCalledWith("zoe"));
    expect(await screen.findByText("Friend request sent")).toBeTruthy();
  });

  it("explains a request that couldn't be sent", async () => {
    api.sendFriendRequest.mockRejectedValue(new Error("No one is called zoe"));
    show();
    fireEvent.click(screen.getByRole("button", { name: "Add friend" }));
    const field = await screen.findByRole("textbox", { name: "Username" });
    fireEvent.change(field, { target: { value: "zoe" } });
    fireEvent.submit(field.closest("form")!);
    expect(await screen.findByText("No one is called zoe")).toBeTruthy();
  });

  it("opens the new group dialog", async () => {
    show();
    fireEvent.click(screen.getByRole("button", { name: "New group" }));
    expect(await screen.findByRole("dialog", { name: "New group" })).toBeTruthy();
  });

  it("shows a skeleton while loading and Try again after a failure", () => {
    data.friends = { data: undefined, loading: true };
    show();
    expect(screen.queryByRole("region", { name: "Online" })).toBeNull();
    cleanup();
    data.friends = { data: undefined, loading: false };
    show();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(data.reloadFriends).toHaveBeenCalled();
  });

  it("removes a friend only after confirming", async () => {
    api.unfriend.mockResolvedValue(undefined);
    show();
    const menu = screen.getAllByRole("button", { name: /more|actions|options/i })[0];
    await act(async () => {
      fireEvent.pointerDown(menu!, { button: 0, ctrlKey: false });
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Remove friend" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText("Remove Ana as a friend?")).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(api.unfriend).toHaveBeenCalledWith("ana"));
  });
});
