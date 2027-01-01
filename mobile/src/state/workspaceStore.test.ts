import { beforeEach, expect, it, vi } from "vitest";
import type { Computer, Workspace } from "./types";

const answer = vi.hoisted(() => vi.fn());
const chats = vi.hoisted(() => ({ spaceId: "home" }));
const work = vi.hoisted(() => {
  type State = { workspaces: Workspace[]; computers: Computer[] };
  let state: State = { workspaces: [], computers: [] };
  return {
    getState: () => state,
    setState: (change: Partial<State> | ((state: State) => Partial<State>)) => {
      state = { ...state, ...(typeof change === "function" ? change(state) : change) };
    },
  };
});
const MockServerError = vi.hoisted(
  () =>
    class MockServerError extends Error {
      constructor(
        message: string,
        readonly status: number,
        readonly code?: string,
      ) {
        super(message);
      }
    },
);
vi.mock("./server", () => ({ server: answer, ServerError: MockServerError }));
vi.mock("./store", () => ({ useStore: work }));
vi.mock("./asked", () => ({ askAgain: vi.fn(async () => undefined), useAsked: vi.fn() }));
vi.mock("./chatStore", () => ({
  currentSpaceId: () => chats.spaceId,
  useChats: { getState: () => chats },
}));
vi.mock("@misty-ui/shared/review", () => ({ workspaceStatusId: (status: unknown) => status }));
vi.mock("@misty/agent-kit/host/appRequests", () => ({ askApp: vi.fn(async () => ({})) }));

import { askApp } from "@misty/agent-kit/host/appRequests";
import { bringHere, isHere, putTree, useWorkspaceList } from "./workspaceStore";

const ids = () => work.getState().workspaces.map((item) => item.id);
const localId = (at: number) => `local-${String(at).repeat(36)}`;

beforeEach(() => {
  vi.clearAllMocks();
  chats.spaceId = "home";
  work.setState({ workspaces: [], computers: [] });
  useWorkspaceList.setState({
    items: [],
    revision: 0,
    spaces: {},
    loaded: false,
    problem: undefined,
  });
});

it("shows a Space only its own workspaces, and one nobody placed in every Space", () => {
  const workspace = (rest: Partial<Workspace>) => ({
    id: "w",
    name: "W",
    computerId: "mac",
    ...rest,
  });
  expect(isHere(workspace({ spaceId: "home" }), "home")).toBe(true);
  expect(isHere(workspace({ spaceId: "club" }), "home")).toBe(false);
  expect(isHere(workspace({}), "home")).toBe(true);
  expect(isHere(workspace({ spaceId: "home", leftSpace: "Studio" }), "home")).toBe(false);
});

it("keeps the workspaces of a Space the person left, and not the ones they archived themselves", async () => {
  const entry = { deviceId: "mac", lastActivityAt: 1 };
  answer.mockResolvedValue({
    revision: 4,
    workspaces: [
      { ...entry, id: localId(1), name: "Open", spaceId: "home" },
      { ...entry, id: localId(2), name: "Archived", spaceId: "home", archived: true },
      {
        ...entry,
        id: localId(3),
        name: "Kept",
        spaceId: "gone",
        archived: true,
        leftSpace: "Studio",
      },
    ],
  });
  await useWorkspaceList.getState().load();
  expect(ids()).toEqual([localId(1), localId(3)]);
  expect(useWorkspaceList.getState().spaces[localId(2)]).toBe("home");
  expect(useWorkspaceList.getState().revision).toBe(4);
});

it("takes a computer's answer about one Space without touching the others", () => {
  work.setState({
    workspaces: [
      { id: "closed", name: "Closed", computerId: "mac", spaceId: "home" },
      { id: "club", name: "Club", computerId: "mac", spaceId: "club" },
      { id: "kept", name: "Kept", computerId: "mac", spaceId: "gone", leftSpace: "Studio" },
      { id: "other", name: "Other", computerId: "linux", spaceId: "home" },
    ],
  });
  putTree("mac", "home", {
    repositories: [],
    others: [{ id: "new", name: "New" }],
  } as unknown as Parameters<typeof putTree>[2]);
  expect(ids()).toEqual(["new", "club", "kept", "other"]);
  expect(work.getState().workspaces[0]?.spaceId).toBe("home");
});

it("restores a kept workspace into the open Space", async () => {
  const kept = {
    id: "kept",
    name: "Kept",
    computerId: "mac",
    spaceId: "gone",
    leftSpace: "Studio",
  };
  work.setState({ workspaces: [kept] });
  await bringHere(kept);
  expect(askApp).toHaveBeenCalledWith("mac", "workspaces.change", {
    workspace: "kept",
    change: { space: "home" },
  });
  expect(work.getState().workspaces[0]).toMatchObject({ spaceId: "home", leftSpace: undefined });
});

it("moves un-spaced workspaces to chosen Spaces and syncs /me/work-sync", async () => {
  const w1 = localId(1);
  const w2 = localId(2);
  const archivedId = localId(3);
  work.setState({
    computers: [
      { id: "mac", name: "MacBook", online: true },
      { id: "linux", name: "Linux", online: false },
    ],
  });
  answer
    .mockResolvedValueOnce({
      revision: 2,
      workspaces: [
        { id: w1, name: "API", deviceId: "mac", lastActivityAt: 10 },
        { id: w2, name: "Docs", deviceId: "linux", lastActivityAt: 20 },
        { id: archivedId, name: "Old", deviceId: "mac", archived: true, lastActivityAt: 5 },
      ],
    })
    .mockImplementationOnce(async (_path: string, init: { body: string }) => {
      const sent = JSON.parse(init.body) as { expected_revision: number; workspaces: unknown[] };
      return { revision: sent.expected_revision + 1, workspaces: sent.workspaces };
    });

  await useWorkspaceList.getState().load();
  await useWorkspaceList.getState().moveToSpaces(
    new Map([
      [w1, "eng"],
      [w2, "home"],
    ]),
  );

  expect(answer).toHaveBeenLastCalledWith(
    "/me/work-sync",
    expect.objectContaining({ method: "PUT" }),
  );
  const putBody = JSON.parse((answer.mock.calls.at(-1)?.[1] as { body: string }).body) as {
    expected_revision: number;
    workspaces: { id: string; spaceId?: string; archived?: boolean }[];
  };
  expect(putBody.expected_revision).toBe(2);
  expect(putBody.workspaces.find((item) => item.id === w1)?.spaceId).toBe("eng");
  expect(putBody.workspaces.find((item) => item.id === w2)?.spaceId).toBe("home");
  expect(putBody.workspaces.find((item) => item.id === archivedId)?.archived).toBe(true);
  expect(useWorkspaceList.getState().revision).toBe(3);
  expect(useWorkspaceList.getState().spaces[w1]).toBe("eng");
  expect(useWorkspaceList.getState().spaces[w2]).toBe("home");
  expect(askApp).toHaveBeenCalledWith("mac", "workspaces.change", {
    workspace: w1,
    change: { space: "eng" },
  });
  expect(askApp).not.toHaveBeenCalledWith("linux", expect.anything(), expect.anything());
});

it("retries /me/work-sync PUT once on a 409 revision conflict", async () => {
  const w1 = localId(1);
  answer
    .mockResolvedValueOnce({
      revision: 1,
      workspaces: [{ id: w1, name: "App", deviceId: "mac", lastActivityAt: 1 }],
    })
    .mockRejectedValueOnce(new MockServerError("Conflict", 409, "conflict"))
    .mockResolvedValueOnce({
      revision: 5,
      workspaces: [{ id: w1, name: "App", deviceId: "mac", lastActivityAt: 2 }],
    })
    .mockImplementationOnce(async (_path: string, init: { body: string }) => {
      const sent = JSON.parse(init.body) as { expected_revision: number; workspaces: unknown[] };
      return { revision: 6, workspaces: sent.workspaces };
    });

  await useWorkspaceList.getState().load();
  await useWorkspaceList.getState().moveToSpaces(new Map([[w1, "club"]]));

  expect(useWorkspaceList.getState().revision).toBe(6);
  expect(useWorkspaceList.getState().spaces[w1]).toBe("club");
});
