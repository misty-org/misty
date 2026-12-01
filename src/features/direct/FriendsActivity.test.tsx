import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const spaces = vi.hoisted(() => ({
  watchVoicePresence: vi.fn(() => vi.fn()),
  conversations: [] as { id: string; title: string }[],
}));
vi.mock("@/features/spaces", async (original) => ({
  ...(await original<object>()),
  watchVoicePresence: spaces.watchVoicePresence,
  useMemberPicture: () => null,
  useSpaceConversations: () => ({ conversations: spaces.conversations }),
}));
const voice = vi.hoisted(() => ({ joinVoiceChannel: vi.fn(() => Promise.resolve()) }));
vi.mock("./calls/voice_channels", () => voice);

import { TooltipProvider } from "@misty/ui";
import {
  useMemberAgents,
  useSpacesStore,
  useVoicePresence,
  type MemberAgentStatus,
} from "@/features/spaces";
import type { Person } from "./api";
import { useDirectAccount } from "./direct_account";
import { Face, FriendNow, activityLine, useActivities, type Activity } from "./FriendsActivity";
import { useCallStore } from "./calls/call_store";

const person = (user_id: string, username: string): Person => ({
  user_id,
  username,
  avatar_version: 0,
  since: "2026-11-01T00:00:00Z",
});

const ana = person("ana", "Ana");
const ben = person("ben", "Ben");
const studio = { id: "sp_1", name: "Studio", is_shared: true, is_default: false };
const personal = { id: "sp_me", name: "Personal", is_shared: false, is_default: true };

let seen: Map<string, Activity> = new Map();

function Probe({ friends }: { friends: Person[] }) {
  seen = useActivities(friends);
  return null;
}

function setSpaces(members: string[]) {
  useSpacesStore.setState({
    spaces: [studio, personal] as never,
    membersBySpace: {
      sp_1: members.map((user_id) => ({ user_id, name: user_id === "cy" ? "Cy" : user_id })),
    } as never,
  });
}

function agentsFor(userId: string, agents: MemberAgentStatus[], at = Date.now()) {
  useMemberAgents.setState({ bySpace: { sp_1: { [userId]: { agents, at } } } });
}

beforeEach(() => {
  setSpaces(["ana", "ben", "cy"]);
  useVoicePresence.setState({ bySpace: {} });
  useMemberAgents.setState({ bySpace: {} });
  spaces.watchVoicePresence.mockClear();
  voice.joinVoiceChannel.mockClear();
  spaces.conversations = [{ id: "ch_voice", title: "Lounge" }];
});

afterEach(() => {
  cleanup();
  useDirectAccount.setState({ userId: undefined });
  useCallStore.setState({ speaking: [] });
});

describe("what friends are doing", () => {
  it("watches voice in every shared Space and finds a friend in a voice channel", () => {
    useVoicePresence.setState({ bySpace: { sp_1: { ch_voice: ["ana", "cy"] } } });
    render(<Probe friends={[ana, ben]} />);
    expect(spaces.watchVoicePresence).toHaveBeenCalledWith("sp_1");
    expect(spaces.watchVoicePresence).not.toHaveBeenCalledWith("sp_me");
    expect(activityLine(seen.get("ana"))).toBe("In a voice channel in Studio");
    expect(seen.has("ben")).toBe(false);
  });

  it("finds a friend's working agent, but not a resting one or one heard long ago", () => {
    agentsFor("ana", [
      { id: "a1", name: "Scout", state: "working", doing: "shell" },
      { id: "a2", name: "Nap", state: "resting", doing: "" },
    ]);
    render(<Probe friends={[ana]} />);
    expect(seen.get("ana")?.agents.map((spot) => spot.agent.name)).toEqual(["Scout"]);
    expect(activityLine(seen.get("ana"))).toBe("Scout: running a command in Studio");
    cleanup();
    agentsFor("ana", [{ id: "a1", name: "Scout", state: "working", doing: "shell" }], 0);
    render(<Probe friends={[ana]} />);
    expect(seen.has("ana")).toBe(false);
  });

  it("ignores a friend who isn't a member of that Space", () => {
    setSpaces(["ben"]);
    useVoicePresence.setState({ bySpace: { sp_1: { ch_voice: ["ana"] } } });
    render(<Probe friends={[ana]} />);
    expect(seen.size).toBe(0);
    expect(activityLine(undefined)).toBeUndefined();
  });
});

describe("a friend's now", () => {
  it("shows the voice channel and who is in it, and joins it", () => {
    useDirectAccount.setState({ userId: "me" });
    useCallStore.setState({ speaking: ["ana"] });
    const activity: Activity = {
      voice: { space: studio as never, channelId: "ch_voice", people: ["ana", "cy", "zed"] },
      agents: [],
    };
    render(
      <TooltipProvider>
        <FriendNow friends={[ana]} activity={activity} />
      </TooltipProvider>,
    );
    expect(screen.getByText("Lounge")).toBeTruthy();
    expect(screen.getByText("Ana")).toBeTruthy();
    expect(screen.getByText("Cy")).toBeTruthy();
    expect(screen.getByText("Someone")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Join" }));
    expect(voice.joinVoiceChannel).toHaveBeenCalledWith(
      { spaceId: "sp_1", channelId: "ch_voice", name: "Lounge" },
      "me",
    );
  });

  it("names an unknown channel plainly and offers no Join while signed out", () => {
    spaces.conversations = [];
    const activity: Activity = {
      voice: { space: studio as never, channelId: "ch_gone", people: [] },
      agents: [],
    };
    render(<FriendNow friends={[]} activity={activity} />);
    expect(screen.getByText("Voice channel")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Join" })).toBeNull();
  });

  it("shows what a friend's agents are doing and up to three files", () => {
    const activity: Activity = {
      agents: [
        {
          space: studio as never,
          agent: {
            id: "a1",
            name: "Scout",
            state: "needs-you",
            doing: "files",
            files: ["a.ts", "b.ts", "c.ts", "d.ts"],
          },
        },
      ],
    };
    render(
      <TooltipProvider>
        <FriendNow friends={[ana]} activity={activity} />
      </TooltipProvider>,
    );
    expect(screen.getByText("Scout")).toBeTruthy();
    expect(screen.getByText("Waiting for its person")).toBeTruthy();
    expect(screen.getByText("c.ts")).toBeTruthy();
    expect(screen.queryByText("d.ts")).toBeNull();
  });

  it("draws a face with the person's initials", () => {
    render(<Face userId="ana" name="Ana Lee" />);
    expect(screen.getByText("AL")).toBeTruthy();
  });
});
