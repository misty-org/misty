import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const navigate = vi.hoisted(() => vi.fn());
vi.mock("react-router-dom", async (original) => ({
  ...(await original<object>()),
  useNavigate: () => navigate,
}));
vi.mock("@/features/spaces", async (original) => ({
  ...(await original<object>()),
  useMemberPicture: () => null,
  useSpacePicture: () => null,
  spaceChatPath: (id: string) => `/spaces/${id}`,
}));
vi.mock("./api", () => ({ directApi: { openDm: vi.fn(), personBanner: vi.fn() } }));
const data = vi.hoisted(() => ({
  friends: { data: undefined as unknown, loading: false },
  shared: { data: undefined as unknown, error: undefined as unknown, reload: vi.fn() },
  mutual: { data: undefined as unknown, error: undefined as unknown, reload: vi.fn() },
  reloadDms: vi.fn(() => Promise.resolve()),
}));
vi.mock("./direct_data", () => ({
  useFriends: () => data.friends,
  useSharedSpaces: () => data.shared,
  useMutualFriends: () => data.mutual,
  reloadDms: data.reloadDms,
  dmPath: (id: string) => `/dms/${id}`,
}));

import { NoticeViewport, TooltipProvider } from "@misty/ui";
import { directApi, type DirectConversation, type Person } from "./api";
import { DmProfile, DmWelcome } from "./DmPeople";
import { useStatusStore } from "./status_store";

const api = vi.mocked(directApi);

const person = (user_id: string, username: string): Person => ({
  user_id,
  username,
  avatar_version: 0,
  since: "2026-03-04T12:00:00Z",
});

const ana = person("ana", "Ana");
const ben = person("ben", "Ben");

function profile() {
  const onRemove = vi.fn();
  const onBlock = vi.fn();
  render(
    <TooltipProvider>
      <DmProfile person={ana} onRemove={onRemove} onBlock={onBlock} now={<p>In a call</p>} />
      <NoticeViewport />
    </TooltipProvider>,
  );
  return { onRemove, onBlock };
}

beforeEach(() => {
  navigate.mockReset();
  api.openDm.mockReset();
  api.personBanner.mockResolvedValue(new Blob([]));
  data.friends = {
    data: { friends: [ana], incoming: [], outgoing: [], blocked: [] },
    loading: false,
  };
  data.shared = { data: undefined, error: undefined, reload: vi.fn() };
  data.mutual = { data: undefined, error: undefined, reload: vi.fn() };
});

afterEach(() => {
  cleanup();
  useStatusStore.setState({ byUser: {} });
});

describe("someone's profile", () => {
  it("shows their status, what they're doing now and since when we're friends", () => {
    useStatusStore.setState({
      byUser: {
        ana: { user_id: "ana", status: "online", custom_emoji: "🎨", custom_text: "Drawing" },
      },
    });
    profile();
    expect(screen.getByText("🎨 Drawing")).toBeTruthy();
    expect(screen.getByText("In a call")).toBeTruthy();
    expect(screen.getByText("Friends since")).toBeTruthy();
  });

  it("lists shared Spaces and mutual friends, each opening where it leads", async () => {
    data.shared = {
      data: [{ id: "sp_1", name: "Studio", avatar_version: 0 }],
      error: undefined,
      reload: vi.fn(),
    };
    data.mutual = { data: [ben], error: undefined, reload: vi.fn() };
    api.openDm.mockResolvedValue({ id: "dm_ben" } as DirectConversation);
    profile();
    fireEvent.click(screen.getByText("Studio"));
    expect(navigate).toHaveBeenCalledWith("/spaces/sp_1");
    fireEvent.click(screen.getByText("Ben"));
    await waitFor(() => expect(navigate).toHaveBeenCalledWith("/dms/dm_ben"));
    expect(api.openDm).toHaveBeenCalledWith("ben");
  });

  it("offers Try again when a list couldn't load", () => {
    const reload = vi.fn();
    data.shared = { data: undefined, error: new Error("offline"), reload };
    profile();
    expect(screen.getByText("Spaces in common couldn't load")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(reload).toHaveBeenCalledWith({ force: true });
  });

  it("says when opening a mutual friend's conversation fails", async () => {
    data.mutual = { data: [ben], error: undefined, reload: vi.fn() };
    api.openDm.mockRejectedValue(new Error("They blocked you"));
    profile();
    fireEvent.click(screen.getByText("Ben"));
    expect(await screen.findByText("They blocked you")).toBeTruthy();
    expect(navigate).not.toHaveBeenCalled();
  });

  it("has no friend actions for someone who isn't a friend", () => {
    data.friends = {
      data: { friends: [], incoming: [], outgoing: [], blocked: [] },
      loading: false,
    };
    profile();
    expect(screen.queryByText("Friends since")).toBeNull();
  });
});

describe("the top of a conversation", () => {
  const dm = (more: Partial<DirectConversation> = {}) =>
    ({
      id: "dm_1",
      kind: "direct",
      members: [ana],
      read_only: false,
      ...more,
    }) as DirectConversation;

  it("welcomes a group by its name", () => {
    render(<DmWelcome dm={dm({ kind: "group" })} name="Crew" other={undefined} />);
    expect(screen.getByText("This is the beginning of the Crew group.")).toBeTruthy();
  });

  it("welcomes a one-to-one conversation by the other person's name", () => {
    render(
      <TooltipProvider>
        <DmWelcome dm={dm({ read_only: true })} name="Ana" other={ana} />
      </TooltipProvider>,
    );
    expect(
      screen.getByText("This is the beginning of your direct message history with Ana."),
    ).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Wave to Ana" })).toBeNull();
  });
});
