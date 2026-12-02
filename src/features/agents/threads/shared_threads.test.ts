import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/api/client", async (original) => ({
  ...(await original<object>()),
  apiRequest: vi.fn(async () => ({})),
}));

import { apiRequest } from "@/api/client";
import { spacesDirectory } from "@/features/app-windows";
import type { GlobalAiConversation } from "@/features/agents/conversations/state/conversation_types";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { entriesOf, splitStep, startSharedThreadsSync } from "./shared_threads";

const request = vi.mocked(apiRequest);

const SECRET_KEY = "sk-ant-api03-SECRETKEYVALUE";
const RAW_OUTPUT = "RAW TOOL OUTPUT: 42 rows from the database";

const spaces = [
  { id: "personal", name: "Personal", is_default: true },
  { id: "team", name: "Team" },
];

function chat(
  id: string,
  agentId: string,
  spaceId: string,
  more: Partial<GlobalAiConversation> = {},
) {
  return {
    id,
    agentId,
    spaceId,
    title: `Thread ${id}`,
    createdAt: "2026-11-30T10:00:00Z",
    updatedAt: "2026-11-30T10:00:00Z",
    remote: false,
    messages: [
      {
        id: `${id}-ask`,
        role: "user",
        mode: "ask",
        content: "  Draft the launch plan  ",
        createdAt: "2026-11-30T10:00:00Z",
      },
      {
        id: `${id}-reply`,
        role: "assistant",
        mode: "ask",
        state: "completed",
        content: "Here is the plan.",
        createdAt: "2026-11-30T10:01:00Z",
        progress: [
          { type: "note", text: "private reasoning the model wrote to itself" },
          {
            type: "tool",
            id: "t1",
            name: "Read",
            state: "completed",
            path: "/Users/me/secret-folder/plan.md",
            args: { file_path: "/Users/me/secret-folder/plan.md", apiKey: SECRET_KEY },
            result: RAW_OUTPUT,
            activity: { output: RAW_OUTPUT, result: SECRET_KEY, input: { token: SECRET_KEY } },
          },
          { type: "tool", id: "t2", name: "Bash", state: "completed", result: RAW_OUTPUT },
        ],
      },
      {
        id: `${id}-live`,
        role: "assistant",
        mode: "ask",
        state: "streaming",
        content: "half a reply still being written",
        createdAt: "2026-11-30T10:02:00Z",
      },
    ],
    ...more,
  } as GlobalAiConversation;
}

const agents = [
  { id: "team-agent", space_id: "team", name: "Scout" },
  { id: "own-agent", space_id: "personal", name: "Pal" },
];

function sentTo(path: string) {
  return request.mock.calls.filter(([called]) => called.includes(path));
}

function everyBodySent() {
  return request.mock.calls.map(([, init]) =>
    String((init as RequestInit | undefined)?.body ?? ""),
  );
}

describe("what an agent thread publishes", () => {
  it("publishes what was asked, the reply, and one line per step, nothing more", () => {
    const entries = entriesOf(chat("c1", "team-agent", "team"));
    expect(entries.map((entry) => [entry.kind, entry.key])).toEqual([
      ["ask", "c1-ask:ask"],
      ["step", "c1-reply:steps"],
      ["reply", "c1-reply:reply"],
    ]);
    expect(entries[0]!.body).toBe("Draft the launch plan");
    expect(entries[2]!.body).toBe("Here is the plan.");
    const steps = entries[1]!.body.split("\n").map(splitStep);
    expect(steps).toHaveLength(2);
    expect(steps[0]!.target).toBe("plan.md");
    const all = JSON.stringify(entries);
    expect(all).not.toContain(RAW_OUTPUT);
    expect(all).not.toContain(SECRET_KEY);
    expect(all).not.toContain("secret-folder");
    expect(all).not.toContain("private reasoning");
    expect(all).not.toContain("half a reply");
  });

  it("caps a very long message", () => {
    const long = chat("c2", "team-agent", "team");
    long.messages[0]!.content = "x".repeat(50000);
    expect(entriesOf(long)[0]!.body.length).toBe(20000);
  });
});

describe("shared threads sync", () => {
  let stop: () => void = () => undefined;

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    request.mockClear();
    spacesDirectory.provide(
      Object.assign(() => undefined, {
        getState: () => ({ spaces, load: async () => undefined }),
      }) as never,
    );
    usePersonalAgentsStore.setState({ agents } as never);
  });

  afterEach(() => {
    stop();
    vi.useRealTimers();
  });

  async function sync(conversations: GlobalAiConversation[]) {
    useMistyStore.setState({ accountId: "me", conversations, working: false });
    stop = startSharedThreadsSync();
    await vi.advanceTimersByTimeAsync(1600);
  }

  it("publishes a shared Space's thread and nothing from Personal", async () => {
    await sync([
      chat("shared-1", "team-agent", "team"),
      chat("personal-1", "own-agent", "personal"),
      chat("personal-2", "team-agent", "personal"),
      chat("tutor-1", "team-agent", "team", { place: "tutor" }),
    ]);
    const paths = request.mock.calls.map(([path]) => path);
    expect(paths.every((path) => path.startsWith("/spaces/team/"))).toBe(true);
    expect(paths.some((path) => path.includes("personal"))).toBe(false);
    expect(paths.some((path) => path.includes("tutor-1"))).toBe(false);

    const [put] = sentTo("/spaces/team/agent-threads/shared-1");
    expect(put?.[1]).toMatchObject({ method: "PUT" });
    expect(JSON.parse(String(put?.[1]?.body))).toEqual({
      agent_id: "team-agent",
      title: "Thread shared-1",
      state: "resting",
    });

    const [post] = sentTo("/spaces/team/agent-threads/shared-1/entries");
    const posted = JSON.parse(String(post?.[1]?.body)) as { entries: { kind: string }[] };
    expect(posted.entries.map((entry) => entry.kind)).toEqual(["ask", "step", "reply"]);
  });

  it("never sends raw tool output, tool results or keys", async () => {
    await sync([chat("shared-2", "team-agent", "team")]);
    const sent = everyBodySent().join("\n");
    expect(sent).not.toBe("");
    expect(sent).not.toContain(RAW_OUTPUT);
    expect(sent).not.toContain(SECRET_KEY);
    expect(sent).not.toContain("private reasoning");
  });

  it("sends only what changed on the next save", async () => {
    const first = chat("shared-3", "team-agent", "team");
    await sync([first]);
    request.mockClear();

    const later = {
      ...first,
      messages: [
        ...first.messages.filter((message) => message.state !== "streaming"),
        {
          id: "shared-3-ask-2",
          role: "user",
          mode: "ask",
          content: "Now the budget",
          createdAt: "2026-11-30T10:05:00Z",
        },
      ],
    } as GlobalAiConversation;
    useMistyStore.setState({ conversations: [later] });
    await vi.advanceTimersByTimeAsync(1600);

    expect(sentTo("/agent-threads/shared-3").filter(([, init]) => init?.method === "PUT")).toEqual(
      [],
    );
    const [post] = sentTo("/agent-threads/shared-3/entries");
    expect(JSON.parse(String(post?.[1]?.body))).toEqual({
      entries: [{ key: "shared-3-ask-2:ask", kind: "ask", body: "Now the budget" }],
    });
  });
});
