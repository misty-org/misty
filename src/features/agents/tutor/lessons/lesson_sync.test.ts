import { beforeEach, describe, expect, it, vi } from "vitest";

type Message = { id: string; role: string; content: string; state?: string; invocationId?: string };
type Chat = { id: string; agentId?: string; messages: Message[]; updatedAt?: string };
type Misty = { accountId: string; conversations: Chat[] } & Record<string, unknown>;

const host = vi.hoisted(() => {
  const misty = { current: {} as Record<string, unknown> };
  const listeners = new Set<(state: unknown, previous: unknown) => void>();
  return {
    misty,
    listeners,
    store: {
      getState: () => misty.current,
      setState: (patch: Record<string, unknown>) => {
        const previous = misty.current;
        misty.current = { ...previous, ...patch };
        for (const listener of [...listeners]) listener(misty.current, previous);
      },
      subscribe: (listener: (state: unknown, previous: unknown) => void) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
    },
    lessons: {} as Record<string, { appliedRuns: string[]; status?: string }>,
    loaded: [] as string[],
    applied: [] as Record<string, unknown>[],
    removed: [] as string[],
    modes: {} as Record<string, string>,
    setModes: [] as [string, string][],
    selected: [] as string[],
    deleted: [] as string[],
    renamed: [] as [string, string][],
  };
});

vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: host.store,
}));
vi.mock("@/features/agents/plans/store", () => ({
  useCollaborationStore: {
    getState: () => ({
      modeFor: (id: string) => host.modes[id],
      setMode: async (id: string, mode: string) => {
        host.setModes.push([id, mode]);
      },
    }),
  },
}));
vi.mock("./lesson_store", () => ({
  useLessonStore: {
    getState: () => ({
      lessons: host.lessons,
      load: async (account: string) => {
        host.loaded.push(account);
      },
      apply: (input: Record<string, unknown>) => host.applied.push(input),
      remove: (id: string) => host.removed.push(id),
    }),
  },
}));

import { followLessons } from "./lesson_sync";

const misty = () => host.misty.current as unknown as Misty;

const user = (id: string): Message => ({ id, role: "user", content: "teach me" });
const answer = (id: string, content: string, state = "completed"): Message => ({
  id,
  role: "assistant",
  content,
  state,
  invocationId: `run-${id}`,
});

function finishReply(chatId: string, reply: Message) {
  host.store.setState({
    conversations: misty().conversations.map((chat) =>
      chat.id === chatId ? { ...chat, messages: [...chat.messages.slice(0, -1), reply] } : chat,
    ),
  });
}

beforeEach(() => {
  host.listeners.clear();
  host.lessons = {};
  host.loaded = [];
  host.applied = [];
  host.removed = [];
  host.modes = {};
  host.setModes = [];
  host.selected = [];
  host.deleted = [];
  host.renamed = [];
  host.misty.current = {
    accountId: "acct",
    conversations: [
      { id: "c1", agentId: "ada", messages: [user("u1"), answer("a1", "", "running")] },
    ],
    newConversation: vi.fn(async () => {
      host.store.setState({
        conversations: [...misty().conversations, { id: "lesson-2", messages: [] }],
      });
      return "lesson-2";
    }),
    renameConversation: vi.fn(async (id: string, title: string) => {
      host.renamed.push([id, title]);
    }),
    selectConversation: (id: string) => host.selected.push(id),
    deleteConversation: vi.fn(async (id: string) => {
      host.deleted.push(id);
    }),
  };
});

describe("followLessons", () => {
  it("loads the account's lessons and applies a finished lesson reply in its own chat", async () => {
    const stop = followLessons("acct");
    expect(host.loaded).toEqual(["acct"]);
    finishReply("c1", answer("a1", 'Let us start. [LESSON:{"title":"Fractions"}]'));
    await vi.waitFor(() => expect(host.applied).toHaveLength(1));
    expect(host.applied[0]).toMatchObject({
      lessonId: "c1",
      runId: "run-a1",
      patch: { title: "Fractions" },
      agentId: "ada",
    });
    finishReply("c1", answer("a1", 'Let us start. [LESSON:{"title":"Fractions"}]'));
    await Promise.resolve();
    expect(host.applied).toHaveLength(1);
    stop();
  });

  it("treats every reply in a teaching chat as a lesson reply", async () => {
    host.modes = { c1: "teach" };
    followLessons("acct");
    finishReply("c1", answer("a1", "Plain words."));
    await vi.waitFor(() => expect(host.applied).toHaveLength(1));
  });

  it("ignores ordinary replies, other accounts and unfinished replies", async () => {
    followLessons("acct");
    finishReply("c1", answer("a1", "Plain words."));
    finishReply("c1", answer("a1", "[ROUTE:continue]", "running"));
    host.store.setState({ accountId: "other" });
    finishReply("c1", answer("a1", "[ROUTE:continue]"));
    await Promise.resolve();
    expect(host.applied).toHaveLength(0);
  });

  it("forgets a lesson whose chat is gone", () => {
    host.lessons = { c1: { appliedRuns: [] } };
    followLessons("acct");
    host.store.setState({ conversations: [] });
    expect(host.removed).toEqual(["c1"]);
  });

  it("skips a run a lesson already took", async () => {
    host.lessons = { other: { appliedRuns: ["run-a1"] } };
    followLessons("acct");
    finishReply("c1", answer("a1", "[ROUTE:continue]"));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(host.applied).toHaveLength(0);
  });

  it("moves the turn into a new lesson when the chat already holds one", async () => {
    host.lessons = { c1: { appliedRuns: ["old"], status: "active" } };
    followLessons("acct");
    finishReply("c1", answer("a1", "On to decimals. [ROUTE:new:Decimals]"));
    await vi.waitFor(() => expect(host.applied).toHaveLength(1));
    expect(host.setModes).toEqual([["lesson-2", "teach"]]);
    expect(host.renamed).toEqual([["lesson-2", "Decimals"]]);
    expect(host.selected).toEqual(["lesson-2"]);
    expect(host.deleted).toEqual(["c1"]);
    const lesson = misty().conversations.find((chat) => chat.id === "lesson-2")!;
    expect(lesson.messages.map((m) => m.id)).toEqual(["u1", "a1"]);
    expect(host.applied[0]).toMatchObject({
      lessonId: "lesson-2",
      route: { kind: "new", title: "Decimals" },
    });
  });

  it("moves the turn back into the lesson it resumes, keeping the rest of the chat", async () => {
    host.lessons = { old: { appliedRuns: ["r0"], status: "active" } };
    host.misty.current = {
      ...host.misty.current,
      conversations: [
        { id: "old", messages: [user("o1")] },
        {
          id: "c1",
          messages: [user("u0"), answer("a0", "hi"), user("u1"), answer("a1", "", "running")],
        },
      ],
    };
    followLessons("acct");
    finishReply("c1", answer("a1", "Back to it. [ROUTE:resume:old]"));
    await vi.waitFor(() => expect(host.applied).toHaveLength(1));
    expect(host.applied[0]).toMatchObject({ lessonId: "old" });
    const chats = Object.fromEntries(
      misty().conversations.map((chat) => [chat.id, chat.messages.map((m) => m.id)]),
    );
    expect(chats).toEqual({ old: ["o1", "u1", "a1"], c1: ["u0", "a0"] });
    expect(host.deleted).toEqual([]);
    expect(host.selected).toEqual(["old"]);
  });
});
