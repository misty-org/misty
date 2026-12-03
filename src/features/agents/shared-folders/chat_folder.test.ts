import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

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

import {
  chatProjectOf,
  isProjectChat,
  useChatFolder,
  useChatFolders,
  useLinkedFolders,
  useProjectChats,
} from "./chat_folder";
import { useUserStore } from "@/features/account/core";

const store = () => useChatFolders.getState();
const sent = (command: string) => native.calls.filter(([name]) => name === command);
const project = {
  spaceId: "s1",
  projectId: "p1",
  repo: "misty-org/web",
  key: "WEB",
  name: "Website",
};

beforeEach(() => {
  native.calls.length = 0;
  native.replies = {};
  useChatFolders.setState({
    byConversation: {},
    failed: {},
    draft: null,
    draftProject: null,
    projects: null,
    projectChats: null,
  });
});

describe("where a chat works", () => {
  it("reads a chat's folder once, however many ask at the same time", async () => {
    native.replies.chat_folder = { path: "/scratch/c1", kind: "scratch" };
    const [a, b] = await Promise.all([store().load("c1"), store().load("c1")]);
    expect(a).toEqual({ path: "/scratch/c1", kind: "scratch", project: null });
    expect(b).toBe(a);
    expect(sent("chat_folder")).toHaveLength(1);
  });

  it("shows the folder in the chat, and says when it couldn't be read", async () => {
    native.replies.chat_folder = new Error("no db");
    const { result } = renderHook(() => useChatFolder("c2"));
    await waitFor(() => expect(result.current.failed).toBe(true));
    expect(result.current.loaded).toBe(false);
    native.replies.chat_folder = { path: "/repo", kind: "project", project: null };
    result.current.retry();
    await waitFor(() => expect(result.current.folder).toBe("/repo"));
    expect(result.current).toMatchObject({ kind: "project", loaded: true, failed: false });
    expect(chatProjectOf("c2")).toBe("/repo");
  });

  it("points a chat at a folder picked on this computer", async () => {
    native.replies.chat_folder_choose = "/Users/me/site";
    native.replies.project_folder_list = [{ path: "/Users/me/site", lastUsedAt: 1 }];
    expect(await store().choose("c3")).toBe("/Users/me/site");
    expect(store().byConversation.c3).toEqual({
      path: "/Users/me/site",
      kind: "project",
      project: null,
    });
    await waitFor(() => expect(store().projects).toHaveLength(1));
  });

  it("keeps a new chat's pick until the chat exists, then gives it the folder", async () => {
    native.replies.chat_folder_choose = "/Users/me/site";
    native.replies.project_folder_list = [];
    await store().choose("draft");
    const { result } = renderHook(() => useChatFolder(undefined));
    expect(result.current).toMatchObject({
      folder: "/Users/me/site",
      kind: "project",
      loaded: true,
    });
    store().adoptDraft("c4");
    await waitFor(() =>
      expect(sent("chat_folder_use")[0]?.[1]).toMatchObject({
        conversation: "c4",
        path: "/Users/me/site",
      }),
    );
    expect(store().draft).toBeNull();
  });

  it("puts the old folder back when switching folders fails", async () => {
    useChatFolders.setState({
      byConversation: { c5: { path: "/old", kind: "project", project: null } },
    });
    native.replies.chat_folder_use = new Error("missing");
    await expect(store().use("c5", "/new")).rejects.toThrow("missing");
    expect(store().byConversation.c5!.path).toBe("/old");
  });

  it("moves a chat into a Project's clone and out to a scratch folder", async () => {
    useChatFolders.setState({ projectChats: { c6: "/old" } });
    native.replies.chat_folder_project = { path: "/worktrees/web/c6", kind: "repo", project: null };
    await store().useProject("c6", project);
    expect(store().byConversation.c6).toEqual({ path: "/worktrees/web/c6", kind: "repo", project });
    expect(sent("chat_folder_project")[0]![1]).toMatchObject({ projectKey: "WEB", task: null });
    expect(store().projectChats).toEqual({});
    native.replies.chat_folder_scratch = { path: "/scratch/c6", kind: "scratch" };
    await store().scratch("c6");
    expect(store().byConversation.c6!.kind).toBe("scratch");
  });

  it("holds a Project picked for a new chat, and clears it for scratch", async () => {
    await store().useProject("draft", project);
    const { result } = renderHook(() => useChatFolder("draft"));
    expect(result.current).toMatchObject({ kind: "repo", project });
    await store().scratch(undefined);
    expect(store().draftProject).toBeNull();
  });

  it("forgets a project folder, and reads again the chats that used it", async () => {
    useChatFolders.setState({
      projects: [
        { path: "/a", lastUsedAt: 1 },
        { path: "/b", lastUsedAt: 2 },
      ],
      draft: "/a",
      byConversation: { c7: { path: "/a", kind: "project", project: null } },
    });
    native.replies.chat_folder = { path: "/scratch/c7", kind: "scratch" };
    await store().forgetProject("/a");
    expect(store().projects).toEqual([{ path: "/b", lastUsedAt: 2 }]);
    expect(store().draft).toBeNull();
    await waitFor(() => expect(store().byConversation.c7!.kind).toBe("scratch"));
  });

  it("knows which chats work in a project, and the linked folders", async () => {
    native.replies.chat_folder_projects = { c8: "/repo" };
    native.replies.project_folder_list = [{ path: "/repo", lastUsedAt: 1 }];
    useUserStore.setState({ accountId: "acct" });
    const chats = renderHook(() => useProjectChats());
    await waitFor(() => expect(chats.result.current).toEqual({ c8: "/repo" }));
    expect(isProjectChat("c8")).toBe(true);
    expect(isProjectChat("c9")).toBe(false);
    const linked = renderHook(() => useLinkedFolders());
    await waitFor(() =>
      expect(linked.result.current).toEqual({ folders: ["/repo"], picked: "/repo" }),
    );
  });

  it("picks where a project goes", async () => {
    native.replies.project_parent_pick = "/Users/me/projects";
    expect(await store().pickProjectParent()).toBe("/Users/me/projects");
  });

  it("forgets every chat's folder when the account changes", () => {
    useUserStore.setState({ accountId: "first" });
    useChatFolders.setState({
      byConversation: { c1: { path: "/x", kind: "scratch", project: null } },
    });
    useUserStore.setState({ accountId: "second" });
    expect(store().byConversation).toEqual({});
  });
});
