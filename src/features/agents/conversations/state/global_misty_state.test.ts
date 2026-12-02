import "./global_misty_state.test_fixtures";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations";
import { assertMistyAvailable } from "./availability";
import { requestHostContext } from "@/features/agents/conversations/context/context_bridge";
import { useMistyStore } from "./use_misty_store";
import { useSpacesStore } from "@/features/spaces";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { localChats } from "./local_chats";
describe("Global Misty state", () => {
  beforeEach(() => {
    window.localStorage.clear();
    useMistyStore.getState().setAccount("");
    useMistyStore.setState({
      working: false,
      context: [],
      handoff: undefined,
      targets: [],
      thinkingMode: "normal",
    });
    useSpacesStore.setState({
      spaces: [],
    });
  });
  it("preserves the draft and prevents model work when Agents admission fails", async () => {
    const create = vi.spyOn(aiSurfaceAPI, "createInvocation");
    vi.mocked(assertMistyAvailable).mockRejectedValueOnce(new Error("Agents unavailable"));
    useMistyStore.setState({
      accountId: "account-a",
      query: "keep this draft",
      working: false,
    });
    await useMistyStore.getState().submitAnswer("keep this draft");
    expect(create).not.toHaveBeenCalled();
    expect(useMistyStore.getState()).toMatchObject({
      query: "keep this draft",
      working: false,
      error: "Agents unavailable",
    });
  });
  it("keeps an explicit selection handoff when the focused view changes", async () => {
    const create = vi
      .spyOn(aiSurfaceAPI, "createInvocation")
      .mockRejectedValueOnce(new Error("stop after admission"));
    const selected = {
      kind: "text" as const,
      content: "selected source",
      contentHash: "revision-1",
      object: {
        kind: "note",
        id: "source",
        spaceId: "work",
      },
    };
    useMistyStore.setState({
      accountId: "account-a",
      activeConversationId: "conversation-a",
      conversations: [
        {
          id: "conversation-a",
          agentId: "default-misty",
          title: "Misty",
          spaceId: "work",
          createdAt: "2026-09-10",
          updatedAt: "2026-09-10",
          messages: [],
          remote: true,
        },
      ],
      context: [],
      handoff: {
        spaceId: "work",
        selection: selected,
        context: [
          {
            id: "source",
            kind: "note",
            title: "Source",
            attached: true,
            spaceId: "work",
            source: "current",
            privacy: "private",
          },
        ],
      },
    });
    await useMistyStore.getState().submitAnswer("Explain this");
    expect(create).toHaveBeenCalledWith(
      expect.objectContaining({
        selection: selected,
        context: expect.arrayContaining([
          expect.objectContaining({
            id: "source",
          }),
        ]),
      }),
    );
  });
  it("does not overwrite a new response with a late history refresh", async () => {
    let finish!: (value: never[]) => void;
    vi.spyOn(localChats, "conversations").mockImplementationOnce(
      () => new Promise((resolve) => (finish = resolve)),
    );
    useMistyStore.setState({
      accountId: "account-a",
      working: false,
    });
    const loading = useMistyStore.getState().loadConversations();
    useMistyStore.setState({
      working: true,
      activeConversationId: "new-response",
    });
    const messages = useMistyStore.getState().conversations;
    await vi.waitFor(() => expect(finish).toBeTypeOf("function"));
    finish([]);
    await loading;
    expect(useMistyStore.getState().conversations).toBe(messages);
    expect(useMistyStore.getState().activeConversationId).toBe("new-response");
    expect(useMistyStore.getState().conversationsLoading).toBe(false);
  });
  it("runs companion calls in the mode they name, without implicit page context", async () => {
    const create = vi
      .spyOn(aiSurfaceAPI, "createInvocation")
      .mockRejectedValueOnce(new Error("stop after admission"));
    useMistyStore.setState({
      accountId: "account-a",
      executionMode: "agent",
      activeConversationId: "companion",
      selectedAgentId: "default-misty",
      conversations: [
        {
          id: "companion",
          agentId: "default-misty",
          title: "Companion",
          createdAt: "",
          updatedAt: "",
          messages: [],
          remote: true,
        },
      ],
    });
    await useMistyStore.getState().submitAnswer(
      "Explain agents",
      [],
      undefined,
      [],
      {
        conversationId: "companion",
        context: [],
      },
      {
        executionMode: "user",
      },
    );
    expect(create).toHaveBeenCalledWith(
      expect.objectContaining({
        mode: "companion",
        executionMode: "user",
        context: [],
      }),
    );
    expect(useMistyStore.getState().executionMode).toBe("user");
  });
  it("does not admit a request stopped while availability was pending", async () => {
    let admit!: () => void;
    vi.mocked(assertMistyAvailable).mockReturnValueOnce(
      new Promise((resolve) => {
        admit = resolve;
      }),
    );
    const create = vi.spyOn(aiSurfaceAPI, "createInvocation");
    useMistyStore.setState({
      accountId: "account-a",
      working: false,
    });
    const pending = useMistyStore.getState().submitAnswer("obsolete request");
    await useMistyStore.getState().cancelResponse?.();
    admit();
    await pending;
    expect(create).not.toHaveBeenCalled();
    expect(useMistyStore.getState().working).toBe(false);
  });
  it("keeps Deep thinking when creating the first conversation", async () => {
    const create = vi
      .spyOn(aiSurfaceAPI, "createInvocation")
      .mockRejectedValueOnce(new Error("stop after admission"));
    useMistyStore.setState({
      accountId: "account-a",
      activeConversationId: "",
      conversations: [],
      selectedAgentId: "default-misty",
      thinkingMode: "deep",
    });
    await useMistyStore.getState().submitAnswer("Think this through");
    expect(create).toHaveBeenCalledWith(
      expect.objectContaining({
        thinkingMode: "deep",
      }),
    );
    expect(useMistyStore.getState().conversations[0]?.reasoningEffort).toBe("xhigh");
  });
  it("replaces old manual context with the current view", async () => {
    vi.mocked(requestHostContext).mockResolvedValueOnce({
      context: [
        {
          id: "visible-note",
          kind: "note",
          title: "Visible",
          spaceId: "work",
          attached: true,
          source: "current",
          privacy: "private",
        },
      ],
    });
    const create = vi
      .spyOn(aiSurfaceAPI, "createInvocation")
      .mockRejectedValueOnce(new Error("stop after admission"));
    useMistyStore.setState({
      accountId: "account-a",
      activeConversationId: "conversation-a",
      selectedAgentId: "default-misty",
      targets: [
        {
          kind: "pane",
          paneId: "old-pane",
          spaceId: "family",
        },
      ],
      context: [
        {
          id: "stale-note",
          kind: "note",
          title: "Stale",
          spaceId: "family",
          attached: true,
          source: "server",
          privacy: "private",
        },
      ],
      conversations: [
        {
          id: "conversation-a",
          agentId: "default-misty",
          title: "Misty",
          spaceId: "work",
          createdAt: "2026-09-22",
          updatedAt: "2026-09-22",
          messages: [],
          remote: true,
        },
      ],
    });
    await useMistyStore.getState().submitAnswer("Summarize this");
    expect(requestHostContext).toHaveBeenCalledWith(
      expect.objectContaining({
        targets: [],
      }),
    );
    const input = create.mock.calls[create.mock.calls.length - 1]?.[0];
    expect(input?.context).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          id: "visible-note",
        }),
      ]),
    );
    expect(input?.context).not.toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          id: "stale-note",
        }),
      ]),
    );
  });
  it("restores the conversation's agent and preserves an explicit new-agent selection", async () => {
    const conversation = {
      id: "research-chat",
      agentId: "research",
      title: "Research",
      spaceId: "work",
      createdAt: "2026-09-22",
      updatedAt: "2026-09-22",
      messages: [],
      remote: true,
      messageBeforeSeq: undefined,
      hasOlderMessages: false,
    };
    vi.spyOn(localChats, "conversations").mockResolvedValue([conversation]);
    useMistyStore.setState({
      accountId: "account-a",
      activeConversationId: "",
      selectedAgentId: undefined,
    });
    await useMistyStore.getState().loadConversations();
    expect(useMistyStore.getState()).toMatchObject({
      activeConversationId: "research-chat",
      selectedAgentId: "research",
    });
    useMistyStore.setState({
      activeConversationId: "",
      selectedAgentId: "default-misty",
    });
    await useMistyStore.getState().loadConversations();
    expect(useMistyStore.getState()).toMatchObject({
      activeConversationId: "",
      selectedAgentId: "default-misty",
    });
  });
  it("uses the originating conversation after workspace preparation changes the active view", async () => {
    const createInvocation = vi
      .spyOn(aiSurfaceAPI, "createInvocation")
      .mockRejectedValueOnce(new Error("stop after admission"));
    const base = {
      title: "Ask",
      createdAt: "2026-09-08T00:00:00Z",
      updatedAt: "2026-09-08T00:00:00Z",
      messages: [],
      remote: true,
    };
    useMistyStore.setState({
      accountId: "account-a",
      working: false,
      activeConversationId: "other",
      conversations: [
        {
          ...base,
          id: "origin",
          spaceId: "work",
        },
        {
          ...base,
          id: "other",
          spaceId: "family",
        },
      ],
      context: [],
    });
    await useMistyStore.getState().submitAnswer("Create a task", [], undefined, [], {
      conversationId: "origin",
      context: [],
    });
    expect(createInvocation).toHaveBeenCalledWith(
      expect.objectContaining({
        conversationId: "origin",
      }),
    );
    expect(
      useMistyStore.getState().conversations.find((item) => item.id === "other")?.messages,
    ).toEqual([]);
  });
  it("does not retarget a global Ask follow-up based on old message text", async () => {
    useSpacesStore.setState({
      spaces: [
        {
          id: "family-space",
          name: "Family",
          kind: "workspace",
        } as never,
      ],
    });
    const createInvocation = vi
      .spyOn(aiSurfaceAPI, "createInvocation")
      .mockRejectedValueOnce(new Error("stop after binding"));
    useMistyStore.setState({
      accountId: "account-a",
      activeConversationId: "conversation-a",
      conversations: [
        {
          id: "conversation-a",
          agentId: "default-misty",
          title: "hello",
          spaceId: "work",
          createdAt: "2026-08-25T00:00:00.000Z",
          updatedAt: "2026-08-25T00:00:00.000Z",
          messages: [
            {
              id: "message-a",
              role: "user",
              mode: "ask",
              content: "how many people are currently in family space?",
              createdAt: "2026-08-25T00:00:00.000Z",
              state: "completed",
            },
          ],
          remote: true,
        },
      ],
    });
    await useMistyStore.getState().submitAnswer("can you check again");
    expect(createInvocation).toHaveBeenCalledWith(
      expect.objectContaining({
        conversationId: "conversation-a",
      }),
    );
    expect(useMistyStore.getState().conversations[0]?.spaceId).toBe("work");
    createInvocation.mockRestore();
  });
  it("deduplicates context by its semantic destination", () => {
    useMistyStore.getState().setContext([
      {
        id: "route:/spaces/space-1/chat",
        kind: "route",
        title: "Current Space view",
        href: "/spaces/space-1/chat",
        source: "current",
        spaceId: "space-1",
      },
      {
        id: "route:/spaces/space-1/files",
        kind: "route",
        title: "Current Space view",
        href: "/spaces/space-1/files",
        source: "current",
        spaceId: "space-1",
      },
      {
        id: "file-one",
        kind: "file",
        title: "Plan.md",
        source: "current",
        localPath: "/tmp/Plan.md",
      },
      {
        id: "file-two",
        kind: "file",
        title: "Plan.md",
        source: "current",
        localPath: "/tmp/Plan.md",
      },
    ]);
    expect(useMistyStore.getState().context).toHaveLength(2);
  });
  it("shows the prompt before preparation and takes it back if preparation fails", async () => {
    let fail!: (error: Error) => void;
    vi.mocked(assertMistyAvailable).mockReturnValueOnce(
      new Promise((_resolve, reject) => {
        fail = reject;
      }),
    );
    useMistyStore.setState({
      accountId: "account-a",
      working: false,
      query: "Draft the launch note",
      selectedAgentId: "default-misty",
      activeConversationId: "conversation-a",
      conversations: [
        {
          id: "conversation-a",
          agentId: "default-misty",
          title: "Misty",
          createdAt: "2026-10-08",
          updatedAt: "2026-10-08",
          messages: [],
          remote: true,
        },
      ],
    });
    const pending = useMistyStore.getState().submitAnswer("Draft the launch note");
    expect(useMistyStore.getState()).toMatchObject({ working: true, query: "" });
    expect(
      useMistyStore.getState().conversations[0].messages.map((m) => [m.role, m.state]),
    ).toEqual([
      ["user", "completed"],
      ["assistant", "pending"],
    ]);
    fail(new Error("Agents unavailable"));
    await pending;
    expect(useMistyStore.getState()).toMatchObject({
      working: false,
      query: "Draft the launch note",
      error: "Agents unavailable",
    });
    expect(useMistyStore.getState().conversations[0].messages).toEqual([]);
  });
  it("authenticates worker resume hints against canonical history without admitting work", async () => {
    const create = vi.spyOn(aiSurfaceAPI, "createInvocation");
    const expected = {
      accountId: "account-a",
      agentId: "research",
      conversationId: "research-chat",
      invocationId: "resumed",
    };
    useMistyStore.setState({
      ...expected,
      selectedAgentId: "research",
      activeConversationId: "research-chat",
      working: false,
      invocationId: "old",
      error: null,
    });
    const history = vi.spyOn(localChats, "conversations").mockResolvedValue([
      {
        id: "research-chat",
        agentId: "research",
        title: "Research",
        spaceId: "work",
        createdAt: "2026-09-22",
        updatedAt: "2026-09-22",
        remote: true,
        messageBeforeSeq: undefined,
        hasOlderMessages: false,
        messages: [
          {
            id: "reply",
            role: "assistant",
            content: "Done",
            state: "completed",
            invocationId: "resumed",
            mode: "ask",
            createdAt: "2026-09-22",
          },
        ],
      },
    ]);
    await useMistyStore.getState().loadConversations(true, { ...expected, invocationId: "forged" });
    expect(useMistyStore.getState().invocationId).toBe("old");
    await useMistyStore.getState().loadConversations(true, expected);
    expect(useMistyStore.getState()).toMatchObject({
      invocationId: "resumed",
      invocationConversationId: "research-chat",
      working: false,
    });
    expect(useMistyStore.getState().conversations[0].messages[0].content).toBe("Done");
    expect(create).not.toHaveBeenCalled();
    history.mockRestore();
  });
});
