import { act, cleanup, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ChatChanges } from "@/features/agents/context-panel/chat_activity_api";
import { useEditorReveal } from "@/features/agents/context-panel/editor/editor_reveal";
import { useFilesStore } from "@/features/agents/context-panel/files/files_store";
import type { Item } from "@misty/work/turns/turn_item_types";
import { TurnReviewOwner } from "./turn_review_context";
import { turnReviewFiles } from "@misty/work/turns/turn_review";
import { useTurnWorkingFile } from "./use_turn_working_file";

const { changes, pane, state, readFile } = vi.hoisted(() => ({
  changes: vi.fn(),
  pane: vi.fn(),
  readFile: vi.fn(),
  state: {
    account: "person",
    profile: { id: "profile" },
    windowId: "window",
    identity: { spaceId: "space" as string | null },
    view: "view",
    folder: "/chats/thread",
    focused: true,
  },
}));

vi.mock("@/features/agents/context-panel/chat_activity_api", () => ({
  chatActivityAPI: { changes },
}));
vi.mock("@/features/agents/context-panel/files/files_api", () => ({ filesAPI: { readFile } }));
vi.mock("@/features/agents/context-panel/side_panel_store", () => ({
  useSidePanel: { getState: () => ({ open: pane }) },
}));
vi.mock("@/features/agents/context-panel/project_api", () => ({ errorText: String }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/agents/personal/agent_account", () => ({
  useAgentAccountId: () => state.account,
  agentAccountId: () => state.account,
}));
vi.mock("@/features/agents/shared-folders/chat_folder", () => {
  const getState = () => ({
    byConversation: { thread: { path: state.folder, kind: "chat" } },
    failed: {},
  });
  return {
    useChatFolders: Object.assign((selector: (input: unknown) => unknown) => selector(getState()), {
      getState,
    }),
  };
});
vi.mock("@/features/app-windows", () => {
  const store = Object.assign((selector: (input: unknown) => unknown) => selector(state), {
    getState: () => state,
  });
  return {
    useProfileWindowStore: store,
    useSpaceWindowStore: store,
    useWorkspaceStore: { getState: () => ({ layout: { focusedPaneId: "pane", root: {} } }) },
    dockLeaves: () => [{ id: "pane", activeViewId: state.view }],
    useWorkspaceViewFocused: () => state.focused,
    useWorkspaceViewId: () => "view",
  };
});

const path = "src/a.ts";
const absolute = "/chats/thread/src/a.ts";
const patch = "@@ -3 +3 @@\n-old\n+recorded\n";
const base = {
  id: "item",
  threadId: "thread",
  turnId: "run",
  ordinal: 0,
  status: "completed",
} as const;
const input = (name = path): Item => ({
  ...base,
  type: "file_change",
  path: name,
  changes: [{ kind: "update", path: name, diff: patch }],
});
const content = {
  kind: "text",
  text: "one\ntwo\nnew live text",
  size: 21,
  mtimeMs: 4,
  truncated: false,
} as const;
const data = (open = false): ChatChanges => ({
  current: 2,
  turns: [
    { runId: "run", n: 1, files: 1 },
    { runId: "newer", n: 2, files: 1 },
  ],
  large: false,
  places: [
    {
      kind: "chat",
      root: "/chats/thread",
      files: [
        {
          path: absolute,
          relative: path,
          added: 1,
          removed: 1,
          created: false,
          deleted: false,
          binary: false,
          large: false,
          before: "old",
          after: "recorded",
        },
      ],
    },
  ],
  workingFile: { path: absolute, content: open ? content : undefined },
});

function review(name = path, item = input(name), conversationId = "thread") {
  const items = [item];
  const file = turnReviewFiles([{ path: name }], items)[0];
  const hook = renderHook(() => useTurnWorkingFile(conversationId, "run", items), {
    wrapper: ({ children }: { children: ReactNode }) => (
      <TurnReviewOwner.Provider
        value={{ account: "person", conversationId: "thread", spaceId: "space", personal: false }}
      >
        {children}
      </TurnReviewOwner.Provider>
    ),
  });
  return { file, resolve: () => hook.result.current?.(file, () => true) };
}

beforeEach(() => {
  state.account = "person";
  state.identity.spaceId = "space";
  state.folder = "/chats/thread";
  state.profile.id = "profile";
  state.windowId = "window";
  state.view = "view";
  state.focused = true;
  useFilesStore.setState({ activeFilePath: null, fileStates: {}, dirtyPaths: {}, openFiles: [] });
  useEditorReveal.getState().clear();
  vi.clearAllMocks();
  changes
    .mockReset()
    .mockImplementation((_id, n, request) => (n ? data(request.open) : { ...data(), places: [] }));
});
afterEach(cleanup);

it("looks up an exact run twice and opens the live text at its hunk without replacing the recorded patch", async () => {
  const { file, resolve } = review();
  const open = await resolve();
  expect(changes.mock.calls).toEqual([
    ["thread"],
    ["thread", 1, { account: "person", runId: "run", path, open: false }],
  ]);
  expect(useFilesStore.getState().openFiles).toEqual([]);
  expect(await open?.()).toBe(true);
  expect(changes.mock.calls.slice(2)).toEqual([
    ["thread"],
    ["thread", 1, { account: "person", runId: "run", path, open: true }],
  ]);
  expect(useFilesStore.getState().fileStates[absolute]?.content).toEqual(content);
  expect(useEditorReveal.getState().target).toEqual({ path: absolute, line: 3 });
  expect(readFile).not.toHaveBeenCalled();
  expect(pane).toHaveBeenCalledWith("files");
  expect(file.changes).toEqual([{ path, patch: "--- a/src/a.ts\n+++ b/src/a.ts\n" + patch }]);
});

it("accepts an exact recorded absolute tool path, never a suffix or an outside file", async () => {
  const tool = (file_path: string): Item => ({
    ...base,
    type: "tool",
    name: "Edit",
    pictures: [],
    input: { file_path, old_string: "a", new_string: "b" },
  });
  for (const name of ["a.ts", "/other/src/a.ts", "/chats/thread/src/b.ts"]) {
    expect(await review(name, tool(name)).resolve()).toBeUndefined();
  }
  const open = await review(absolute, tool(absolute)).resolve();
  expect(await open?.()).toBe(true);
  expect(useEditorReveal.getState().target).toEqual({ path: absolute, line: 1 });
});

it("doesn't request file access for untrusted paths, deletions, mismatched identities or another patch", async () => {
  for (const name of [
    "../src/a.ts",
    "/chats/../src/a.ts",
    "src/./a.ts",
    "src//a.ts",
    "src/a.ts\0",
    "src\\..\\a.ts",
    "file:///other",
  ]) {
    expect(await review(name).resolve()).toBeUndefined();
  }
  const edit = input();
  for (const item of [
    { ...edit, threadId: "other" },
    { ...edit, turnId: "other" },
    { ...base, type: "file_change", path, changes: [{ kind: "delete", path }] },
    { ...base, type: "file_change", path, changes: [], diff: "--- a/src/a.ts\n+++ /dev/null\n" },
    { ...base, type: "file_change", path, changes: [], diff: "--- a/b.ts\n+++ b/b.ts\n" },
  ] as Item[])
    expect(await review(path, item).resolve()).toBeUndefined();
  expect(review(path, edit, "other").resolve()).toBeUndefined();
  state.focused = false;
  expect(review().resolve()).toBeUndefined();
  state.focused = true;
  state.identity.spaceId = null;
  expect(review().resolve()).toBeUndefined();
  expect(changes).not.toHaveBeenCalled();
});

it("denies ambiguous or absent host verification, inaccessible changes, different runs and loans", async () => {
  const cases: Array<(result: ChatChanges) => void> = [
    (result) => {
      result.workingFile = undefined;
    },
    (result) => {
      result.places = [];
    },
    (result) => {
      result.places[0].files[0].deleted = true;
    },
    (result) => {
      result.places[0].files[0].binary = true;
    },
    (result) => {
      result.places[0].files[0].path = "/elsewhere/a.ts";
    },
    (result) => {
      result.places[0].root = "/elsewhere";
    },
    (result) => {
      result.places[0].kind = "lent";
    },
    (result) => {
      result.places.push({ ...result.places[0], kind: "lent" });
    },
    (result) => {
      result.turns[1].runId = "run";
    },
    (result) => {
      result.turns[0].runId = "different";
    },
  ];
  for (const mutate of cases) {
    const result = data();
    mutate(result);
    changes.mockResolvedValueOnce(data()).mockResolvedValueOnce(result);
    expect(await review().resolve()).toBeUndefined();
  }
  expect(pane).not.toHaveBeenCalled();
});

it("rejects a changed turn or deleted live target on click", async () => {
  const open = await review().resolve();
  changes.mockResolvedValueOnce({ ...data(), turns: [{ runId: "run", n: 2, files: 1 }] });
  expect(await open?.()).toBe(false);
  changes
    .mockResolvedValueOnce(data())
    .mockResolvedValueOnce({ ...data(true), workingFile: undefined });
  expect(await open?.()).toBe(false);
  expect(useFilesStore.getState().openFiles).toEqual([]);
});

it.each(["account", "profile", "windowId", "space", "view", "folder"])(
  "drops an in-flight open when the %s changes",
  async (key) => {
    const open = await review().resolve();
    changes.mockResolvedValueOnce(data()).mockImplementationOnce(async () => {
      if (key === "space") state.identity.spaceId = "other";
      else if (key === "profile") state.profile.id = "other";
      else Object.assign(state, { [key]: "other" });
      return data(true);
    });
    expect(await open?.()).toBe(false);
    expect(pane).not.toHaveBeenCalled();
    expect(useFilesStore.getState().openFiles).toEqual([]);
  },
);

it("keeps any pending editor draft if it became dirty before the open", async () => {
  const open = await review().resolve();
  act(() => useFilesStore.setState({ activeFilePath: "other", dirtyPaths: { other: true } }));
  expect(await open?.()).toBe(false);
  expect(useFilesStore.getState().activeFilePath).toBe("other");
  expect(useFilesStore.getState().dirtyPaths).toEqual({ other: true });
  expect(pane).not.toHaveBeenCalled();
});
