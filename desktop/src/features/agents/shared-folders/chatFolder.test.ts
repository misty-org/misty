import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  calls: [] as Array<[string, Record<string, unknown>]>,
  replies: {} as Record<string, unknown>,
}));
vi.mock("@api/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    native.calls.push([command, args]);
    const reply = native.replies[command];
    if (reply instanceof Error) throw reply;
    return reply;
  }),
}));

import { useChatFolder, useChatFolders } from "./chatFolder";

const store = () => useChatFolders.getState();
const sent = (command: string) => native.calls.filter(([name]) => name === command);

beforeEach(() => {
  native.calls.length = 0;
  native.replies = {};
  useChatFolders.setState({ byConversation: {}, failed: {} });
});

describe("where a chat works", () => {
  it("reads a chat's folder once, however many ask at the same time", async () => {
    native.replies.chat_folder = { path: "/clone/web", kind: "chat" };
    const [a, b] = await Promise.all([store().load("c1"), store().load("c1")]);
    expect(a).toEqual({ path: "/clone/web", kind: "chat" });
    expect(b).toBe(a);
    expect(sent("chat_folder")).toHaveLength(1);
  });

  it("shows the chat's own folder, and says when it couldn't be read", async () => {
    native.replies.chat_folder = { path: "/clone/web", kind: "chat" };
    const { result } = renderHook(() => useChatFolder("c2"));
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current).toMatchObject({ folder: "/clone/web", kind: "chat" });

    native.replies.chat_folder = new Error("no db");
    const failing = renderHook(() => useChatFolder("c3"));
    await waitFor(() => expect(failing.result.current.failed).toBe(true));
  });

  it("has no folder for a draft", () => {
    const { result } = renderHook(() => useChatFolder(undefined));
    expect(result.current).toMatchObject({ folder: "", kind: "none", loaded: true });
    expect(sent("chat_folder")).toHaveLength(0);
  });
});
