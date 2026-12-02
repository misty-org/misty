import { beforeEach, describe, expect, it, vi, type Mock } from "vitest";

type Options = Record<string, (...args: never[]) => unknown>;

const host = vi.hoisted(() => {
  const misty = { current: {} as Record<string, unknown> };
  const listeners = new Set<() => void>();
  return {
    misty,
    listeners,
    store: {
      getState: () => misty.current,
      setState: (next: unknown) => {
        const patch =
          typeof next === "function"
            ? (next as (s: Record<string, unknown>) => Record<string, unknown>)(misty.current)
            : next;
        misty.current = { ...misty.current, ...(patch as Record<string, unknown>) };
        for (const listener of [...listeners]) listener();
      },
      subscribe: (listener: () => void) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
    },
    options: [] as Options[],
    closedVoices: 0,
    readResults: [] as [string, string | undefined][],
    readFails: undefined as Error | undefined,
    onCall: false,
    readings: [] as { added: string[]; ended: boolean }[],
    notices: [] as Record<string, unknown>[],
    opened: [] as string[],
    settings: [] as string[],
    threads: [] as unknown[][],
    soundOn: 0,
    remembered: [] as string[],
    forgot: 0,
    trailed: [] as unknown[],
    tasks: {
      handoffFor: vi.fn((_id: string) => undefined as unknown),
      lesson: vi.fn(async () => "lesson-id"),
      reassign: vi.fn(async () => "reassigned"),
      handOff: vi.fn<(request: unknown) => Promise<string>>(async () => "handed"),
      showHandoff: vi.fn(),
      openHandoff: vi.fn(),
    },
  };
});

vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: host.store,
}));
vi.mock("@/features/agents/conversations/state/global_misty_conversation_scope", () => ({
  conversationForGlobalPrompt: vi.fn(async () => "global-conv"),
}));
vi.mock("./companion_conversation", () => ({
  CompanionConversation: class {
    constructor(options: Options) {
      host.options.push(options);
    }
    async readResult(id: string, voice?: string) {
      if (host.readFails) throw host.readFails;
      host.readResults.push([id, voice]);
    }
  },
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ show: async () => undefined, setFocus: async () => undefined }),
}));
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn(async (url: string) => {
    host.opened.push(url);
  }),
}));
vi.mock("@/features/settings", () => ({
  openSettings: (page: string) => host.settings.push(page),
}));
vi.mock("@misty/ui", () => ({
  notify: (notice: Record<string, unknown>) => host.notices.push(notice),
}));
vi.mock("@/features/voice", () => ({
  onCall: vi.fn(async () => host.onCall),
  soundOn: vi.fn(async () => {
    host.soundOn++;
  }),
  openReading: vi.fn(() => {
    const reading = { added: [] as string[], ended: false };
    host.readings.push(reading);
    return {
      add: (sentence: string) => reading.added.push(sentence),
      end: async () => {
        reading.ended = true;
      },
    };
  }),
}));
vi.mock("./companion_conversation_history", () => ({
  mergeVoiceTurn: (chat: { messages: unknown[] }, turn: unknown) => ({
    ...chat,
    messages: [...chat.messages, turn],
  }),
  voiceContext: (chat: { id: string } | undefined) => (chat ? `history of ${chat.id}` : ""),
}));
vi.mock("./companion_trail", () => ({
  withTrail: vi.fn(async (screens: unknown[]) => {
    host.trailed.push(screens);
    return { screens, drawn: false };
  }),
}));
vi.mock("./tutor_conversation", () => ({
  tutorConversation: vi.fn(async () => "tutor-conv"),
  keptTutorTurns: (chat: Record<string, unknown>) => ({ ...chat, kept: true }),
}));
vi.mock("./cursor_companion_tasks", () => ({
  CursorCompanionTasks: class {
    constructor() {
      return host.tasks;
    }
  },
  taskReply: (_s: unknown, id: string) => {
    for (const chat of (host.misty.current.conversations ?? []) as {
      messages: Record<string, unknown>[];
    }[]) {
      const found = chat.messages.find((m) => m.role === "assistant" && m.invocationId === id);
      if (found) return found;
    }
    return undefined;
  },
}));
vi.mock("./tutor_handoff", () => ({
  handoffAgents: () => [{ id: "ada", name: "Ada" }],
  openAgentThread: (...args: unknown[]) => host.threads.push(args),
}));
vi.mock("./tutor_task_voice", () => ({ taskVoice: () => "qwen-ryan" }));
vi.mock("./tutor_style", () => ({
  tutorStyle: () => ["shorter"],
  rememberTutorStyle: vi.fn(async (line: string) => {
    host.remembered.push(line);
  }),
  forgetTutorStyle: vi.fn(async () => {
    host.forgot++;
  }),
}));

import { CursorCompanionVoice } from "./cursor_companion_voice";

function fakeSession(patch: Record<string, unknown> = {}) {
  const changes: Record<string, unknown>[] = [];
  const s: Record<string, unknown> & {
    state: Record<string, unknown>;
    conversationVoice?: unknown;
    conversationScope?: { conversationId: string; tutor?: boolean };
    pointer: { present: Mock };
    sketch: { show: Mock; readOut: Mock; release: Mock; follow: Mock };
  } = {
    accountId: "acct",
    disposed: false,
    turn: 1,
    nativeReady: true,
    captures: [],
    state: { phase: "idle", mode: "team", teach: false },
    delegatedTask: undefined,
    conversationScope: undefined,
    conversationVoice: undefined,
    recordingOrigin: undefined,
    toured: true,
    onlyDisplay: undefined,
    handed: { files: [], images: [] },
    tour: { running: false, answered: vi.fn(), start: vi.fn() },
    pointer: { present: vi.fn() },
    sketch: { show: vi.fn(), readOut: vi.fn(), release: vi.fn(), follow: vi.fn() },
    active: vi.fn(() => true),
    originIsCurrent: vi.fn(() => true),
    turnOrigin: () => ({ conversationId: "", tutor: !s.state.teach }),
    closeConversationVoice: vi.fn(() => {
      s.conversationVoice = undefined;
    }),
    change: (next: Record<string, unknown>) => {
      changes.push(next);
      Object.assign(s.state, next);
    },
    maybeHide: vi.fn(),
    notice: vi.fn(),
    stopAudio: vi.fn(),
    clearFocus: vi.fn(),
    setSpoken: vi.fn(),
    capture: vi.fn(async () => [
      { source: "desktop-display", primary: true, display: { id: 1 } },
      { source: "desktop-display", primary: false, display: { id: 2 } },
      { source: "desktop-window", display: { id: 1 } },
    ]),
    withFocusCapture: vi.fn(async (shots: unknown[]) => shots),
    ...patch,
  };
  return { s, changes };
}

const started = async (voice: CursorCompanionVoice) => {
  voice.start();
  const options = host.options.at(-1)!;
  const id = await (options.conversation as () => Promise<string>)();
  return { options, id };
};

beforeEach(() => {
  host.listeners.clear();
  host.misty.current = { accountId: "acct", conversations: [], working: false, error: null };
  host.options = [];
  host.readResults = [];
  host.readFails = undefined;
  host.onCall = false;
  host.readings = [];
  host.notices = [];
  host.opened = [];
  host.settings = [];
  host.threads = [];
  host.soundOn = 0;
  host.remembered = [];
  host.forgot = 0;
  host.trailed = [];
  for (const fn of Object.values(host.tasks)) fn.mockClear();
  vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
});

describe("CursorCompanionVoice.start", () => {
  it("opens the tutor conversation once and reuses it while it is current", async () => {
    const { s } = fakeSession();
    const voice = new CursorCompanionVoice(s as never);
    const { id } = await started(voice);
    expect(id).toBe("tutor-conv");
    expect(s.conversationScope).toEqual({ conversationId: "tutor-conv", tutor: true });
    expect(voice.start()).toBe(s.conversationVoice);
    expect(host.options).toHaveLength(1);
  });

  it("opens the open chat's conversation while teaching", async () => {
    const { s } = fakeSession();
    s.state.teach = true;
    const voice = new CursorCompanionVoice(s as never);
    const { id } = await started(voice);
    expect(id).toBe("global-conv");
  });

  it("cancels opening when the account changed", async () => {
    const { s } = fakeSession();
    const voice = new CursorCompanionVoice(s as never);
    voice.start();
    host.misty.current.accountId = "other";
    await expect((host.options[0]!.conversation as () => Promise<string>)()).rejects.toThrow(
      "Voice session canceled.",
    );
    expect(s.creatingConversation).toBe(false);
  });

  it("refuses work once the conversation changed", async () => {
    const { s } = fakeSession();
    const voice = new CursorCompanionVoice(s as never);
    const { options } = await started(voice);
    (s.originIsCurrent as ReturnType<typeof vi.fn>).mockReturnValue(false);
    expect(() => (options.assertCurrent as () => void)()).toThrow("Voice conversation changed.");
  });

  it("saves each heard and answered turn into the conversation", async () => {
    const { s, changes } = fakeSession();
    host.misty.current.conversations = [{ id: "tutor-conv", place: "tutor", messages: [] }];
    host.tasks.handoffFor
      .mockReturnValueOnce(undefined)
      .mockReturnValueOnce({ agentId: "ada", conversationId: "t" });
    const voice = new CursorCompanionVoice(s as never);
    const { options } = await started(voice);
    (options.onTranscript as (id: string, text: string) => void)("t1", "hello");
    (options.onDone as (turn: unknown) => void)({
      id: "t1",
      prompt: "hello",
      reply: "Hi.",
      interrupted: false,
    });
    const chat = (
      host.misty.current.conversations as { messages: unknown[]; kept?: boolean }[]
    )[0]!;
    expect(chat.kept).toBe(true);
    expect(chat.messages).toEqual([
      { id: "t1", prompt: "hello", reply: "", interrupted: false },
      {
        id: "t1",
        prompt: "hello",
        reply: "Hi.",
        interrupted: false,
        handoff: { agentId: "ada", conversationId: "t" },
      },
    ]);
    expect(changes.at(-1)).toEqual({ phase: "idle" });
    (options.onDone as (turn: unknown) => void)({
      id: "t2",
      prompt: "",
      reply: "",
      interrupted: false,
    });
    expect(chat.messages).toHaveLength(2);
  });

  it("closes the session and shows the error", async () => {
    const { s, changes } = fakeSession();
    s.state.teach = true;
    const voice = new CursorCompanionVoice(s as never);
    const { options } = await started(voice);
    (options.onError as (error: Error) => void)(new Error("Engine crashed"));
    expect(host.misty.current.error).toBe("Voice: Engine crashed");
    expect(changes.at(-1)).toEqual({ phase: "idle", visible: true, error: "Engine crashed" });
    expect(s.conversationVoice).toBeUndefined();
  });

  it("gives the agents, the running task and the history as context", async () => {
    const { s } = fakeSession({
      delegatedTask: {
        id: "inv",
        conversationId: "t",
        handoff: { agentId: "ada", instruction: "Write it", key: "k" },
      },
    });
    host.misty.current = { ...host.misty.current, working: true, invocationId: "inv" };
    const voice = new CursorCompanionVoice(s as never);
    const { options } = await started(voice);
    host.misty.current.conversations = [{ id: "tutor-conv", messages: [] }];
    expect((options.context as (id: string) => unknown)("tutor-conv")).toEqual({
      history: "history of tutor-conv",
      task: 'Ada is working on "Write it"',
      agents: ["Ada"],
    });
  });

  it("captures only the main screen when asked about this screen, and every screen again when asked", async () => {
    const { s } = fakeSession();
    const voice = new CursorCompanionVoice(s as never);
    const { options } = await started(voice);
    const screens = options.screens as (asked?: string) => Promise<unknown[]>;
    const only = await screens("what's on just this screen?");
    expect(only).toHaveLength(2);
    expect(s.onlyDisplay).toBe(1);
    const all = await screens("look at all my screens");
    expect(all).toHaveLength(3);
    expect(s.onlyDisplay).toBeUndefined();
    s.nativeReady = false;
    expect(await screens("hi")).toEqual([]);
  });

  it("passes the answer's actions to the session while it is current", async () => {
    const { s } = fakeSession();
    const voice = new CursorCompanionVoice(s as never);
    const { options } = await started(voice);
    (options.present as (reply: string, run: string) => void)("reply", "run");
    expect(s.pointer.present).toHaveBeenCalledWith("reply", "run", true, "tutor-conv");
    (options.drawing as (a: string, id: string, shown: undefined) => void)("a", "7", undefined);
    expect(s.sketch.show).toHaveBeenCalledWith("a", "voice:7", undefined);
    (options.drawingRead as () => void)();
    expect(s.sketch.readOut).toHaveBeenCalled();
    (options.onNothingHeard as () => void)();
    expect(s.notice).toHaveBeenCalledWith("I didn't hear anything.", 2_500);
    (options.openPage as (url: string) => void)("https://example.com");
    (options.openSettingsPage as (page: string) => void)("voice");
    expect(host.settings).toEqual(["voice"]);
    (options.openChat as () => void)();
    expect(host.tasks.openHandoff).toHaveBeenCalled();
    expect((options.takeHanded as () => unknown)()).toEqual({ files: [], images: [] });
    expect(s.handed).toBeUndefined();
    expect((options.style as () => string[])()).toEqual(["shorter"]);
    (options.remember as (line: string) => void)("shorter");
    (options.forget as () => void)();
    (options.onCaption as (line: string) => void)("Hello.");
    expect(s.setSpoken).toHaveBeenCalledWith("Hello.");
    (options.onPlaying as () => void)();
    expect(s.state.phase).toBe("responding");
    (options.onMuted as () => void)();
    expect(host.notices[0]).toMatchObject({ id: "tutor-muted" });
    (host.notices[0]!.action as { onSelect: () => void }).onSelect();
    (options.onExpired as () => void)();
    expect(s.conversationVoice).toBeUndefined();
    await vi.waitFor(() => expect(host.opened).toEqual(["https://example.com"]));
    expect(host.remembered).toEqual(["shorter"]);
    expect(host.forgot).toBe(1);
    expect(host.soundOn).toBe(1);
  });

  it("starts the tour after the first answer, and hands answers to a running tour", async () => {
    const { s } = fakeSession({ toured: false });
    const voice = new CursorCompanionVoice(s as never);
    const { options } = await started(voice);
    const turn = { prompt: "hi", reply: "Hello", trail: false };
    (options.onAnswered as (turn: unknown) => void)(turn);
    expect((s.tour as { start: ReturnType<typeof vi.fn> }).start).toHaveBeenCalledWith(1);
    (s.tour as { running: boolean }).running = true;
    (options.onAnswered as (turn: unknown) => void)(turn);
    expect((s.tour as { answered: ReturnType<typeof vi.fn> }).answered).toHaveBeenCalledWith(turn);
  });
});

describe("CursorCompanionVoice.tool", () => {
  it("refuses a tool for a conversation that is no longer open", async () => {
    const { s } = fakeSession();
    const voice = new CursorCompanionVoice(s as never);
    await expect(voice.tool({ name: "start_task" } as never, "x")).rejects.toThrow(
      "The voice conversation changed.",
    );
  });

  it("routes tools in a lesson chat to the lesson", async () => {
    const { s } = fakeSession({ conversationScope: { conversationId: "c", tutor: false } });
    const voice = new CursorCompanionVoice(s as never);
    expect(await voice.tool({ name: "start_task" } as never, "c")).toBe("lesson-id");
  });

  it("hands work off, reassigns it and reports on it", async () => {
    const { s } = fakeSession({ conversationScope: { conversationId: "c", tutor: true } });
    const voice = new CursorCompanionVoice(s as never);
    expect(await voice.tool({ name: "get_task_status" } as never, "c")).toBe('{"state":"none"}');
    expect(await voice.tool({ name: "start_task" } as never, "c")).toBe("handed");
    expect(await voice.tool({ name: "reassign_task" } as never, "c")).toBe("reassigned");
    s.delegatedTask = { id: "inv", conversationId: "t" };
    host.misty.current = {
      ...host.misty.current,
      working: true,
      invocationId: "inv",
      conversations: [
        { id: "t", messages: [{ role: "assistant", invocationId: "inv", content: "going" }] },
      ],
      steerResponse: vi.fn(async () => undefined),
      cancelResponse: vi.fn(async () => undefined),
    };
    expect(
      JSON.parse((await voice.tool({ name: "get_task_status" } as never, "c")) as string),
    ).toEqual({
      invocation_id: "inv",
      state: "running",
      reply: "going",
    });
    expect(
      await voice.tool(
        { name: "steer_task", instruction: "faster", invocationId: "" } as never,
        "c",
      ),
    ).toBe("inv");
    expect(host.misty.current.steerResponse).toHaveBeenCalledWith("faster", "t");
    await voice.tool({ name: "cancel_task", invocationId: "inv" } as never, "c");
    expect(host.misty.current.cancelResponse).toHaveBeenCalled();
    await expect(
      voice.tool({ name: "steer_task", invocationId: "x" } as never, "c"),
    ).rejects.toThrow("No matching active task.");
    await expect(voice.tool({ name: "other" } as never, "c")).rejects.toThrow(
      "Unknown companion tool.",
    );
  });

  it("drives the person's screen and reads the agent's steps aloud as they come", async () => {
    const { s } = fakeSession({ conversationScope: { conversationId: "c", tutor: true } });
    host.tasks.handOff.mockResolvedValueOnce("drive-1");
    const voice = new CursorCompanionVoice(s as never);
    expect(await voice.drive("Open settings", "c", "voice-drive:1", "Ada")).toBe("drive-1");
    expect(host.tasks.handOff.mock.calls[0]![0]).toMatchObject({
      name: "start_task",
      agent: "Ada",
      key: "voice-drive:1",
    });
    const reply = (content: string, state = "running") =>
      host.store.setState({
        conversations: [
          { id: "t", messages: [{ role: "assistant", invocationId: "drive-1", content, state }] },
        ],
      });
    reply("Opening settings. Now");
    expect(host.readings[0]!.added).toEqual(["Opening settings."]);
    reply("Opening settings. Now clicking General.", "completed");
    expect(host.readings[0]!.added).toEqual(["Opening settings.", "Now clicking General."]);
    expect(host.readings[0]!.ended).toBe(true);
  });
});

describe("CursorCompanionVoice.speak", () => {
  it("reads a finished task's result and goes back to idle", async () => {
    const { s, changes } = fakeSession();
    const voice = new CursorCompanionVoice(s as never);
    await voice.speak("inv", 1);
    expect(host.readResults).toEqual([["inv", "qwen-ryan"]]);
    expect(changes.at(-1)).toEqual({ phase: "idle", handoff: undefined });
    expect(s.sketch.release).toHaveBeenCalled();
  });

  it("skips reading aloud during a call", async () => {
    host.onCall = true;
    const { s } = fakeSession();
    const voice = new CursorCompanionVoice(s as never);
    await voice.speak("inv", 1);
    expect(host.readResults).toEqual([]);
  });

  it("says speech failed and keeps the answer to retry", async () => {
    host.readFails = new Error("No voice model");
    const { s, changes } = fakeSession();
    const voice = new CursorCompanionVoice(s as never);
    await voice.speak("inv", 1);
    expect(s.speechRetry).toBe("inv");
    expect(changes.at(-1)).toEqual({
      phase: "idle",
      visible: true,
      error: "The answer is saved in the conversation. Speech failed: No voice model",
    });
  });
});

describe("CursorCompanionVoice.settleDelegatedTask", () => {
  const handoff = { agentId: "ada", instruction: "Write", key: "k" };

  it("says the agent is done, offers its chat and reads the result", async () => {
    const { s, changes } = fakeSession({
      delegatedTask: { id: "inv", conversationId: "t", handoff },
    });
    s.state.handoff = {
      task: "inv",
      conversationId: "t",
      agent: { id: "ada", name: "Ada" },
      state: "working",
    };
    host.misty.current = {
      ...host.misty.current,
      invocationId: "inv",
      conversations: [
        {
          id: "t",
          messages: [
            { role: "assistant", invocationId: "inv", content: "Done.", state: "completed" },
          ],
        },
      ],
    };
    const voice = new CursorCompanionVoice(s as never);
    voice.settleDelegatedTask();
    expect(s.delegatedTask).toBeUndefined();
    expect(changes[0]).toMatchObject({ visible: true, handoff: { state: "done" } });
    expect(host.notices[0]).toMatchObject({ id: "tutor-handoff-inv", message: "Ada is done" });
    (host.notices[0]!.action as { onSelect: () => void }).onSelect();
    expect(host.threads).toEqual([["ada", "t"]]);
    expect(s.pointer.present).toHaveBeenCalledWith("Done.", "inv", true);
    await vi.waitFor(() => expect(host.readResults).toEqual([["inv", "qwen-ryan"]]));
  });

  it("says the agent couldn't finish", () => {
    const { s } = fakeSession({ delegatedTask: { id: "inv", conversationId: "t", handoff } });
    s.state.handoff = { task: "inv", agent: { id: "ada", name: "Ada" } };
    s.state.phase = "processing";
    host.misty.current = {
      ...host.misty.current,
      invocationId: "inv",
      conversations: [
        { id: "t", messages: [{ role: "assistant", invocationId: "inv", state: "failed" }] },
      ],
    };
    const voice = new CursorCompanionVoice(s as never);
    voice.settleDelegatedTask();
    expect(s.notice).toHaveBeenCalledWith("Ada couldn't finish this. It's in their chat.");
    expect(s.state.phase).toBe("idle");
  });

  it("waits for a screen the reply is opening, then follows the run that continues it", () => {
    const { s } = fakeSession({ delegatedTask: { id: "inv", conversationId: "t", handoff } });
    host.misty.current = {
      ...host.misty.current,
      invocationId: "inv",
      conversations: [
        {
          id: "t",
          messages: [
            {
              role: "assistant",
              invocationId: "inv",
              state: "completed",
              screenRequest: { state: "pending" },
            },
          ],
        },
      ],
    };
    const voice = new CursorCompanionVoice(s as never);
    voice.settleDelegatedTask();
    expect(s.delegatedTask).toMatchObject({ awaitingContinuation: true });
    expect(voice.ownsContinuation("t")).toBe(true);
    voice.settleDelegatedTask();
    expect(s.delegatedTask).toMatchObject({ id: "inv", awaitingContinuation: true });
    host.misty.current = {
      ...host.misty.current,
      working: true,
      invocationId: "inv-2",
      invocationConversationId: "t",
    };
    voice.settleDelegatedTask();
    expect(s.delegatedTask).toEqual({ id: "inv-2", conversationId: "t", handoff });
    expect(voice.ownsContinuation("t")).toBe(false);
  });

  it("does nothing while the task still runs or for another account", () => {
    const { s } = fakeSession({ delegatedTask: { id: "inv", conversationId: "t", handoff } });
    host.misty.current = { ...host.misty.current, working: true, invocationId: "inv" };
    const voice = new CursorCompanionVoice(s as never);
    voice.settleDelegatedTask();
    expect(s.delegatedTask).toBeDefined();
    host.misty.current.accountId = "other";
    voice.settleDelegatedTask();
    expect(host.tasks.showHandoff).toHaveBeenCalledTimes(1);
  });
});
