import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceMember, SpaceRoleDef } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({ personAvatar: vi.fn(), roles: vi.fn() }));
const agents = vi.hoisted(() => ({
  personal: [] as {
    id: string;
    name: string;
    space_id: string;
    enabled: boolean;
    system_managed?: boolean;
  }[],
  mine: [] as unknown[],
  chats: [] as unknown[],
}));
const conversations = vi.hoisted(() => ({ value: [] as unknown[] }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/features/agents", async (original) => ({
  ...(await original<object>()),
  usePersonalAgentsStore: (select: (state: { agents: unknown[] }) => unknown) =>
    select({ agents: agents.personal }),
  useMistyStore: (select: (state: { conversations: unknown[] }) => unknown) =>
    select({ conversations: agents.chats }),
  useAgentsNow: () => ({ agents: agents.mine }),
}));
vi.mock("@/features/spaces/roles/MemberRolesMenu", () => ({
  MemberRolesMenu: (props: { children: unknown }) => props.children,
}));
vi.mock("@/features/spaces/chat/sidebar/use_space_conversations", () => ({
  useSpaceConversations: (spaceId: string) => ({
    conversations: spaceId ? conversations.value : [],
  }),
}));

import { useAccountPresence } from "@/shared/lib/account_presence";
import { useMemberAgents } from "@/features/spaces/list/member_agents";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useVoicePresence } from "@/features/spaces/list/voice_presence";
import { useSpaceRolesStore } from "@/features/spaces/roles/use_space_roles";
import { ChatMemberList } from "./ChatMemberList";

const space = { id: "sp", name: "Crew", role: "member" } as unknown as Space;

function member(user_id: string, name: string, extra: Partial<SpaceMember> = {}) {
  return { user_id, name, role: "member", role_ids: [], ...extra } as unknown as SpaceMember;
}

function role(id: string, name: string, extra: Partial<SpaceRoleDef> = {}) {
  return {
    id,
    name,
    position: 1,
    color: "",
    permissions: [],
    hoist: false,
    ...extra,
  } as unknown as SpaceRoleDef;
}

function show(extra: Partial<Parameters<typeof ChatMemberList>[0]> = {}) {
  return render(<ChatMemberList space={space} spaceId="sp" currentUserId="me" {...extra} />);
}

const loadMembers = vi.fn(async () => undefined);

beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockReset());
  api.personAvatar.mockRejectedValue(new Error("none"));
  api.roles.mockResolvedValue([]);
  loadMembers.mockReset();
  loadMembers.mockResolvedValue(undefined);
  agents.personal = [];
  agents.mine = [];
  agents.chats = [];
  conversations.value = [];
  useAccountPresence.setState({ byUser: {} });
  useVoicePresence.setState({ bySpace: {} });
  useMemberAgents.setState({ bySpace: {} });
  useSpaceRolesStore.setState({ bySpace: { sp: [] } });
  useSpacesStore.setState({
    spaces: [space],
    membersBySpace: {
      sp: [member("me", "Me"), member("ana", "Ana"), member("bo", "Bo"), member("owner", "Olive")],
    },
    presenceBySpace: {
      sp: [{ user_id: "ana", place: "app", item_id: "sketchpad" }, { user_id: "olive" }],
    },
    loadMembers,
  } as never);
});

afterEach(cleanup);

describe("a channel's member list", () => {
  it("splits people into online and offline, keeping the person online", () => {
    show();
    const text = document.body.textContent ?? "";
    expect(text).toContain("Online");
    expect(text).toContain("Offline");
    expect(screen.getByText("Me")).toBeTruthy();
    expect(screen.getByText("In sketchpad")).toBeTruthy();
    expect(text.indexOf("Bo")).toBeGreaterThan(text.indexOf("Offline"));
  });

  it("takes a person's own status over being seen in the Space", () => {
    useAccountPresence.setState({ byUser: { bo: "dnd", ana: "offline" } as never });
    show();
    const text = document.body.textContent ?? "";
    expect(text.indexOf("Bo")).toBeLessThan(text.indexOf("Offline"));
    expect(screen.queryByText("In sketchpad")).toBeNull();
  });

  it("says who is in a voice channel", () => {
    conversations.value = [{ id: "v1", title: "Lounge" }];
    useVoicePresence.setState({ bySpace: { sp: { v1: ["bo", "ghost"], v2: ["ana"] } } });
    useSpacesStore.setState({
      presenceBySpace: { sp: [{ user_id: "bo" }, { user_id: "ana" }] },
    } as never);
    show();
    expect(screen.getByText("In Lounge")).toBeTruthy();
  });

  it("gives hoisted roles a group of their own", () => {
    useSpaceRolesStore.setState({
      bySpace: {
        sp: [
          role("mods", "Moderators", { hoist: true, position: 5 }),
          role("everyone", "@everyone", { hoist: true, is_default: true }),
        ],
      },
    });
    useSpacesStore.setState({
      membersBySpace: { sp: [member("me", "Me", { role_ids: ["mods"] }), member("ana", "Ana")] },
    } as never);
    show();
    const text = document.body.textContent ?? "";
    expect(text).toContain("Moderators");
    expect(text.indexOf("Me")).toBeLessThan(text.indexOf("Online"));
  });

  it("keeps out the people a private channel's viewer can't see", () => {
    show({ visibleTo: (person) => person.user_id !== "bo" });
    expect(screen.queryByText("Bo")).toBeNull();
  });

  it("nests each person's agents at work under them, with what they are doing", () => {
    useMemberAgents.setState({
      bySpace: {
        sp: {
          ana: {
            at: Date.now(),
            agents: [
              {
                id: "a1",
                name: "Scout",
                state: "working",
                doing: "web",
                files: ["src/deep/page.tsx"],
              },
              { id: "a2", name: "Quill", state: "needs-you", doing: "" },
              { id: "a3", name: "Idle", state: "resting", doing: "" },
            ],
          },
        },
      },
    });
    agents.mine = [
      {
        agent: { id: "a1", name: "Scout" },
        state: "resting",
        doingCode: "",
        files: [],
        conversationId: "x",
      },
      {
        agent: { id: "a5", name: "Rover" },
        state: "working",
        doingCode: "shell",
        files: [],
        conversationId: "chat-1",
      },
    ];
    agents.chats = [{ id: "chat-1", spaceId: "sp" }];
    show();
    expect(screen.getByText("Scout")).toBeTruthy();
    expect(screen.getByText("Editing page.tsx")).toBeTruthy();
    expect(screen.getByText("Waiting for its person")).toBeTruthy();
    expect(screen.getByText("Running a command")).toBeTruthy();
    expect(screen.getByText("Rover")).toBeTruthy();
    expect(screen.queryByText("Idle")).toBeNull();
  });

  it("shows my agents at work on my other computers, once each", () => {
    useMemberAgents.setState({
      bySpace: {
        sp: {
          me: {
            at: Date.now(),
            agents: [
              { id: "a7", name: "Pike", state: "working", doing: "shell" },
              { id: "a5", name: "Rover", state: "working", doing: "shell" },
            ],
          },
        },
      },
    });
    agents.mine = [
      {
        agent: { id: "a5", name: "Rover" },
        state: "working",
        doingCode: "shell",
        files: [],
        conversationId: "chat-1",
      },
    ];
    agents.chats = [{ id: "chat-1", spaceId: "sp" }];
    show();
    expect(screen.getByText("Pike")).toBeTruthy();
    expect(screen.getAllByText("Rover")).toHaveLength(1);
  });

  it("loads the members when none are known and offers Try again when that fails", async () => {
    useSpacesStore.setState({ membersBySpace: {} } as never);
    loadMembers.mockRejectedValueOnce(new Error("down"));
    show();
    await waitFor(() => expect(loadMembers).toHaveBeenCalledWith("sp"));
    const retry = await screen.findByRole("button", { name: "Try again" });
    expect(screen.getByText("Members couldn’t load")).toBeTruthy();
    fireEvent.click(retry);
    await waitFor(() => expect(loadMembers).toHaveBeenCalledTimes(2));
  });
});
