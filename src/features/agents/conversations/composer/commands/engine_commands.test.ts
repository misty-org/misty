import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import type * as UiModule from "@misty/ui";

const native = vi.hoisted(() => ({
  calls: [] as Array<[string, Record<string, unknown>]>,
  replies: {} as Record<string, unknown>,
}));

vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    native.calls.push([command, args]);
    const reply = native.replies[command];
    if (reply instanceof Error) throw reply;
    return typeof reply === "function" ? (reply as (a: unknown) => unknown)(args) : reply;
  }),
}));

const notices = vi.hoisted(() => [] as string[]);
vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof UiModule>()),
  notify: ({ message }: { message: string }) => notices.push(message),
}));

import { runComposerCommand, mistyCommandsFor, type CommandScope } from "./engine_commands";
import { useCommandReport } from "./command_output";
import { useComposerChoices } from "@/features/agents/conversations/composer/controls/composer_choices";
import { useComposerVim } from "@/features/agents/conversations/composer/controls/composer_vim";
import { useContextPanel } from "@/features/agents/context-panel/context_panel_store";
import { useConfirmRequest } from "@/shared/lib/confirm_action";
import { useCollaborationStore } from "@/features/agents/plans/agent_collaboration";

const claudeModes = [
  { id: "default", label: "Ask first", kind: "asks" },
  { id: "acceptEdits", label: "Accept edits", kind: "edits" },
  { id: "plan", label: "Plan", kind: "plans" },
  { id: "bypassPermissions", label: "Bypass", kind: "no_asking" },
];

const concepts = {
  fork_at_turn: "native",
  helpers: "native",
  task_list: "native",
  plan: "native",
  rewind: "covered",
};

function reply(id: string, content: string, extra: Partial<GlobalAiMessage> = {}) {
  return {
    id,
    role: "assistant",
    mode: "ask",
    content,
    createdAt: "2026-11-30T00:00:00.000Z",
    ...extra,
  } as GlobalAiMessage;
}

function scope(extra: Partial<CommandScope> = {}): CommandScope {
  return {
    accountId: "acct",
    engine: "claude",
    folder: "/work",
    messages: [],
    working: false,
    openHistory: vi.fn(),
    stop: vi.fn(async () => undefined),
    plan: vi.fn(async (typed: string) => typed.replace(/^\/plan\s*/, "") || undefined),
    ...extra,
  };
}

beforeEach(() => {
  native.calls.length = 0;
  notices.length = 0;
  native.replies = {
    engines_list: [
      { id: "claude", name: "Claude Code", installed: true, version: "2", modes: claudeModes },
    ],
    engine_concepts: concepts,
    engine_catalog: { commands: [], skills: [] },
    engine_models: [
      { id: "opus-4", label: "Opus", default: true },
      { id: "sonnet-4", label: "Sonnet", default: false },
    ],
    engine_settings_get: {},
  };
  useComposerChoices.setState({ byConversation: {}, draft: { model: "", effort: "" } });
  useCommandReport.setState({ report: undefined });
  useConfirmRequest.setState({ request: null });
});

afterEach(() => {
  useConfirmRequest.getState().request?.answer(false);
});

describe("Misty's own commands in the composer", () => {
  it("leaves text that isn't a command to be sent as it is", async () => {
    expect(await runComposerCommand("hello there", scope())).toBeUndefined();
  });

  it("switches the next message's model by the engine's own name for it", async () => {
    await runComposerCommand("/model sonnet", scope());
    expect(useComposerChoices.getState().draft.model).toBe("sonnet-4");
    expect(notices).toContain("The next message uses Sonnet");
  });

  it("says so when the engine lists no such model, and picks nothing", async () => {
    await runComposerCommand("/model gpt-9", scope());
    expect(useComposerChoices.getState().draft.model).toBe("");
    expect(notices).toContain("This engine has no model called “gpt-9”");
  });

  it("sets how hard the model thinks for the next message", async () => {
    await runComposerCommand("/effort High", scope());
    expect(useComposerChoices.getState().draft.effort).toBe("high");
  });

  it("lists the engine's own modes, then switches to one by its name", async () => {
    await runComposerCommand("/permissions", scope());
    expect(notices.at(-1)).toBe(
      "Type /permissions and one of Ask first, Accept edits, Plan, Bypass or Default",
    );
    await runComposerCommand("/permissions accept edits", scope());
    expect(notices.at(-1)).toBe("The next message runs in Accept edits");
    expect(useCollaborationStore.getState().draftPermissionMode).toBe("acceptEdits");
    await runComposerCommand("/mode nonsense", scope());
    expect(notices.at(-1)).toBe("This engine has no mode called “nonsense”");
  });

  it("asks the agent to save its memory before /clear when there is a reply to keep", async () => {
    const result = await runComposerCommand(
      "/clear",
      scope({ conversationId: "c1", messages: [reply("r1", "hi")] }),
    );
    expect(result?.send).toMatch(/save anything worth keeping to your memory/);
    expect(native.calls.some(([command]) => command === "engine_chat_clear")).toBe(false);
    await result!.after!();
    expect(native.calls.find(([command]) => command === "engine_chat_clear")?.[1]).toMatchObject({
      conversation: "c1",
    });
    expect(notices).toContain("Context cleared");
  });

  it("clears at once when there is nothing to save", async () => {
    const result = await runComposerCommand("/reset", scope({ conversationId: "c1" }));
    expect(result).toBeNull();
    expect(native.calls.some(([command]) => command === "engine_chat_clear")).toBe(true);
  });

  it("copies the latest reply, or the Nth from the end", async () => {
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    const messages = [reply("a", "first"), reply("b", "second")];
    await runComposerCommand("/copy", scope({ messages }));
    expect(writeText).toHaveBeenLastCalledWith("second");
    await runComposerCommand("/copy 2", scope({ messages }));
    expect(writeText).toHaveBeenLastCalledWith("first");
    expect(notices.at(-1)).toBe("Copied reply 2 from the end");
    await runComposerCommand("/copy 5", scope({ messages }));
    expect(notices.at(-1)).toBe("There is no reply to copy yet");
  });

  it("stops a running turn, and says when nothing runs", async () => {
    const running = scope({ working: true });
    await runComposerCommand("/stop", running);
    expect(running.stop).toHaveBeenCalled();
    await runComposerCommand("/stop", scope());
    expect(notices.at(-1)).toBe("Nothing is running");
  });

  it("reports the chat's usage and context from what the engine reported", async () => {
    const messages = [
      reply("a", "one", {
        usage: { input: 1000, output: 200, used: 1200, window: 200000, costUsd: 0.5 },
      }),
    ];
    await runComposerCommand("/usage", scope({ messages }));
    expect(useCommandReport.getState().report?.sections[0]?.rows).toEqual([
      { label: "Replies", value: "1" },
      { label: "Tokens in", value: (1000).toLocaleString() },
      { label: "Tokens out", value: "200" },
      { label: "Cost", value: expect.stringContaining("0.50") },
    ]);
    await runComposerCommand("/context", scope({ messages }));
    expect(useCommandReport.getState().report?.sections[0]?.rows).toContainEqual({
      label: "Full",
      value: "1%",
    });
    await runComposerCommand("/context", scope());
    expect(useCommandReport.getState().report?.sections).toEqual([
      { text: "The engine hasn't reported its context yet in this chat." },
    ]);
  });

  it("shows the chat's status with the engine's modes and the folder", async () => {
    await runComposerCommand("/status", scope({ folder: "" }));
    const rows = useCommandReport.getState().report?.sections[0]?.rows;
    expect(rows).toContainEqual({ label: "Engine", value: "claude" });
    expect(rows).toContainEqual({ label: "Modes", value: "Ask first, Accept edits, Plan, Bypass" });
    expect(rows).toContainEqual({ label: "Folder", value: "None linked" });
  });

  it("opens the right panel for diff and tasks", async () => {
    await runComposerCommand("/diff", scope());
    expect(useContextPanel.getState().tab).toBe("changes");
    await runComposerCommand("/todos", scope());
    expect(useContextPanel.getState().tab).toBe("steps");
  });

  it("turns Vim keys on and off", async () => {
    await runComposerCommand("/vim on", scope());
    expect(useComposerVim.getState().on).toBe(true);
    await runComposerCommand("/vim off", scope());
    expect(useComposerVim.getState().on).toBe(false);
  });

  it("sends what follows /plan after switching to Plan", async () => {
    const result = await runComposerCommand("/plan add a cache", scope());
    expect(result).toEqual({ send: "add a cache" });
  });

  it("asks for a title after /rename", async () => {
    await runComposerCommand("/rename", scope({ conversationId: "c1" }));
    expect(notices.at(-1)).toBe("Type a title after /rename");
  });
});

describe("the engine's own commands", () => {
  it("lets the engine run a command Misty doesn't win, untouched", async () => {
    native.replies.engine_catalog = {
      commands: [{ name: "compact", description: "", source: "builtin", insert: "/compact" }],
      skills: [],
    };
    expect(await runComposerCommand("/compact", scope({ engine: "codex" }))).toBeUndefined();
  });

  it("asks before running a command that can't be undone, and runs nothing on no", async () => {
    native.replies.engine_catalog = {
      commands: [
        { name: "delete", description: "", source: "builtin", insert: "/delete", runs: "misty" },
      ],
      skills: [],
    };
    const pending = runComposerCommand("/delete", scope({ engine: "grok" }));
    await vi.waitFor(() => expect(useConfirmRequest.getState().request).not.toBeNull());
    expect(useConfirmRequest.getState().request?.message).toBe(
      "Delete this chat's engine session for good? This can't be undone.",
    );
    useConfirmRequest.getState().request!.answer(false);
    expect(await pending).toBeNull();
    expect(native.calls.some(([command]) => command === "engine_command_run")).toBe(false);
  });

  it("shows what a command Misty runs for the engine reports", async () => {
    native.replies.engine_catalog = {
      commands: [
        { name: "doctor", description: "", source: "builtin", insert: "/doctor", runs: "misty" },
      ],
      skills: [],
    };
    native.replies.engine_command_run = {
      kind: "info",
      title: "Doctor",
      sections: [{ text: "All good" }],
    };
    const result = await runComposerCommand(
      "/doctor",
      scope({ engine: "agy", conversationId: "c1" }),
    );
    expect(result).toBeNull();
    expect(useCommandReport.getState().report).toEqual({
      title: "Doctor",
      sections: [{ text: "All good" }],
    });
    expect(native.calls.find(([command]) => command === "engine_command_run")?.[1]).toMatchObject({
      engine: "agy",
      name: "doctor",
      conversation: "c1",
    });
  });

  it("sends the prompt an engine command hands back", async () => {
    native.replies.engine_catalog = {
      commands: [
        { name: "review", description: "", source: "builtin", insert: "/review", runs: "misty" },
      ],
      skills: [],
    };
    native.replies.engine_command_run = { kind: "send", text: "Review the diff" };
    expect(await runComposerCommand("/review", scope({ engine: "grok-2" }))).toEqual({
      send: "Review the diff",
    });
  });

  it("offers Misty's own commands only where the engine has no command of that name", () => {
    const rows = mistyCommandsFor("claude", new Set(["usage", "model"]), concepts as never);
    const names = rows.map((row) => row.name);
    expect(names).toContain("model");
    expect(names).not.toContain("usage");
    expect(names).toContain("clear");
  });

  it("leaves out commands only an outside engine has when Misty runs the chat", () => {
    const names = mistyCommandsFor("misty", new Set(), concepts as never).map((row) => row.name);
    expect(names).not.toContain("clear");
    expect(names).toContain("copy");
  });
});
