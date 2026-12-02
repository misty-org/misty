import { beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  rows: [] as unknown[],
  session: null as { engine: string; sessionId: string } | null,
}));
vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string) => {
    if (command === "engine_history_messages") return native.rows;
    if (command === "engine_chat_session") return native.session;
    return undefined;
  }),
}));

import { sessionMessages, syncChat } from "./engine_session_import";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import type { EngineHistoryMessage } from "./engine_history";
import type { GlobalAiConversation } from "@/features/agents/conversations/state/conversation_types";

let seq = 0;
const row = (role: string, text: string, extra: Partial<EngineHistoryMessage> = {}) => ({
  seq: (seq += 1),
  role,
  text,
  ts: `2026-11-30T10:00:${String(seq).padStart(2, "0")}Z`,
  ...extra,
});

beforeEach(() => {
  seq = 0;
  native.rows = [];
  native.session = null;
});

describe("an engine's own session read into a chat", () => {
  it("makes a turn of each prompt, with the engine's steps, thinking and words in its reply", () => {
    const messages = sessionMessages("claude", "s1", [
      row("user", "Fix the build"),
      row("thinking", "Look at CI first"),
      row("assistant", "Checking the logs."),
      row("tool", "Bash", { args: { command: "npm test" }, durationMs: 900, path: "" }),
      row("assistant", "Fixed it.", {
        model: "opus",
        durationMs: 4000,
        usage: { input_tokens: 100, output_tokens: 20 },
      }),
    ]);
    expect(messages).toHaveLength(2);
    expect(messages[0]).toMatchObject({
      role: "user",
      content: "Fix the build",
      importedFrom: "claude:s1",
      createdAt: "2026-11-30T10:00:01.000Z",
    });
    expect(messages[1]).toMatchObject({
      role: "assistant",
      content: "Fixed it.",
      reasoning: "Look at CI first",
      model: "opus",
      durationMs: 4000,
      usage: { input: 100, output: 20 },
    });
    expect(messages[1]!.progress).toEqual([
      { type: "note", text: "Checking the logs." },
      expect.objectContaining({
        type: "tool",
        name: "Bash",
        args: { command: "npm test" },
        durationMs: 900,
      }),
    ]);
  });

  it("leaves out prompts Misty sent and what answered them, and empty prompts", () => {
    const messages = sessionMessages(
      "codex",
      "s2",
      [
        row("user", "[misty] system preamble"),
        row("assistant", "ok"),
        row("user", "   "),
        row("assistant", "nothing"),
        row("user", "Real question"),
        row("assistant", "Real answer"),
      ],
      (text) => text.startsWith("[misty]"),
    );
    expect(messages.map((message) => message.content)).toEqual(["Real question", "Real answer"]);
  });

  it("keeps pictures sent with a prompt, and clips a huge step result", () => {
    const messages = sessionMessages("claude", "s3", [
      row("user", "", { images: ["data:image/jpeg;base64,AAA"] }),
      row("tool", "Read", { result: "x".repeat(5000) }),
    ]);
    expect(messages[0]!.attachments).toEqual([
      expect.objectContaining({ name: "Image 1", mimeType: "image/jpeg", state: "ready" }),
    ]);
    const tool = messages[1]!.progress![0] as { result: string };
    expect(tool.result.length).toBe(4001);
    expect(tool.result.endsWith("…")).toBe(true);
  });

  it("keeps only the newest 400 messages, starting at a prompt", () => {
    const rows = [];
    for (let i = 0; i < 300; i += 1) rows.push(row("user", `q${i}`), row("assistant", `a${i}`));
    const messages = sessionMessages("claude", "s4", rows);
    expect(messages.length).toBeLessThanOrEqual(400);
    expect(messages[0]!.role).toBe("user");
    expect(messages.at(-1)!.content).toBe("a299");
  });
});

describe("syncing a chat with its engine session", () => {
  function chat(messages: GlobalAiConversation["messages"]): GlobalAiConversation {
    return {
      id: "c1",
      title: "Chat",
      createdAt: "2026-11-30T09:00:00Z",
      updatedAt: "2026-11-30T09:00:00Z",
      remote: false,
      messages,
    };
  }

  it("weaves the engine's turns in by time, without repeating prompts Misty sent", async () => {
    useMistyStore.setState({
      conversations: [
        chat([
          {
            id: "u1",
            role: "user",
            mode: "ask",
            content: "Fix the build",
            createdAt: "2026-11-30T10:00:01Z",
          },
          {
            id: "r1",
            role: "assistant",
            mode: "ask",
            content: "Done",
            createdAt: "2026-11-30T10:00:02Z",
          },
        ]),
      ],
    });
    native.session = { engine: "claude", sessionId: "s1" };
    native.rows = [
      row("user", "Fix the build"),
      row("assistant", "Done"),
      row("user", "Typed in the terminal"),
      row("assistant", "Answered there"),
    ];
    await syncChat("c1");
    const contents = useMistyStore.getState().conversations[0]!.messages.map((m) => m.content);
    expect(contents).toEqual(["Fix the build", "Done", "Typed in the terminal", "Answered there"]);
    await syncChat("c1");
    expect(useMistyStore.getState().conversations[0]!.messages).toHaveLength(4);
  });

  it("says so when the chat has no engine session yet", async () => {
    await expect(syncChat("c1")).rejects.toThrow("hasn’t started a session");
  });
});
