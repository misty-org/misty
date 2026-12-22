import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  pull: vi.fn(),
  status: vi.fn(),
}));

vi.mock("./thread_folder", () => ({
  threadFolderPull: mocks.pull,
  threadFolderStatus: mocks.status,
}));
vi.mock("@/api/realtime/realtime_extras", () => ({
  onRealtimeConnection: vi.fn(),
  realtimeConnectionId: () => "",
  onRealtimeMessage: vi.fn(),
}));

import { useFolderSynced } from "@/features/agents/context-panel/folder_synced";
import { useThreadStore } from "./thread_store";
import { handleThreadEvent } from "./thread_runtime";
import {
  formatSyncTooltip,
  hasThreadFolderSync,
  noteThreadFolderPending,
  noteThreadFolderPushed,
  registerThreadFolderPlace,
  resetThreadFolderSyncForTests,
  syncLoadedThreadsOnReconnect,
  syncThreadById,
  syncThreadFolder,
  useThreadFolderSync,
} from "./thread_folder_sync";
import type { ThreadPlace } from "./thread_types";

const place: ThreadPlace = {
  spaceId: "space-1",
  projectId: "proj-1",
  channelId: "chan-1",
  threadId: "thread-1",
  agentId: "agent-1",
};

beforeEach(() => {
  vi.clearAllMocks();
  resetThreadFolderSyncForTests();
  useFolderSynced.setState({ rounds: {} });
  useThreadStore.setState({ channels: {}, threads: {} });
});

describe("thread_folder_sync", () => {
  it("pulls folder, records version and lastSyncedAt, and bumps folderSynced", async () => {
    mocks.pull.mockResolvedValueOnce({
      version: 5,
      files: 3,
      written: 2,
      fetched: 2,
      stayed_elsewhere: [],
    });

    await syncThreadFolder(place);

    expect(mocks.pull).toHaveBeenCalledWith({
      spaceId: "space-1",
      projectId: "proj-1",
      channelId: "chan-1",
      threadId: "thread-1",
    });
    const entry = useThreadFolderSync.getState().byThread["thread-1"];
    expect(entry?.phase).toBe("idle");
    expect(entry?.version).toBe(5);
    expect(entry?.pendingPush).toBe(false);
    expect(typeof entry?.lastSyncedAt).toBe("number");
    expect(useFolderSynced.getState().rounds["thread-1"]).toBe(1);
    expect(hasThreadFolderSync("thread-1")).toBe(true);
  });

  it("coalesces overlapping pulls and runs one follow-up pull", async () => {
    let releaseFirst!: () => void;
    mocks.pull
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            releaseFirst = () =>
              resolve({ version: 5, files: 1, written: 1, fetched: 1, stayed_elsewhere: [] });
          }),
      )
      .mockResolvedValueOnce({
        version: 6,
        files: 2,
        written: 1,
        fetched: 1,
        stayed_elsewhere: [],
      });

    const first = syncThreadFolder(place);
    expect(useThreadFolderSync.getState().byThread["thread-1"]?.phase).toBe("syncing");
    const second = syncThreadFolder(place);
    const third = syncThreadFolder(place);
    expect(second).toBe(first);
    expect(third).toBe(first);
    expect(mocks.pull).toHaveBeenCalledTimes(1);

    releaseFirst();
    await first;
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(mocks.pull).toHaveBeenCalledTimes(2);
    expect(useThreadFolderSync.getState().byThread["thread-1"]?.version).toBe(6);
  });

  it("marks thread pending when pull fails and local status reports a pending push", async () => {
    mocks.pull.mockRejectedValueOnce(new Error("offline"));
    mocks.status.mockResolvedValueOnce({
      localVersion: 4,
      pendingPush: { turnNonce: "turn-1", baseVersion: 4 },
    });

    await syncThreadFolder(place);

    const entry = useThreadFolderSync.getState().byThread["thread-1"];
    expect(entry?.phase).toBe("pending");
    expect(entry?.pendingPush).toBe(true);
    expect(entry?.version).toBe(4);
  });

  it("tracks pushed and pending transitions directly from runner", () => {
    noteThreadFolderPending("thread-1");
    expect(useThreadFolderSync.getState().byThread["thread-1"]?.pendingPush).toBe(true);

    noteThreadFolderPushed("thread-1", 7);
    const entry = useThreadFolderSync.getState().byThread["thread-1"];
    expect(entry?.phase).toBe("idle");
    expect(entry?.pendingPush).toBe(false);
    expect(entry?.version).toBe(7);
    expect(useFolderSynced.getState().rounds["thread-1"]).toBe(1);
  });

  it("pulls all loaded threads on reconnect and supports syncThreadById", async () => {
    mocks.pull.mockResolvedValue({
      version: 8,
      files: 1,
      written: 0,
      fetched: 0,
      stayed_elsewhere: [],
    });
    registerThreadFolderPlace(place);
    useThreadStore.setState({
      threads: {
        "thread-1": {
          messages: [],
          live: {},
          queue: [],
          pins: [],
          loaded: true,
          hasOlder: false,
          error: "",
        },
      },
    } as never);

    syncLoadedThreadsOnReconnect();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(mocks.pull).toHaveBeenCalledTimes(1);

    await syncThreadById("thread-1");
    expect(mocks.pull).toHaveBeenCalledTimes(2);
  });

  it("triggers viewer auto-pull when agent_thread.lease is released", async () => {
    mocks.pull.mockResolvedValueOnce({
      version: 9,
      files: 2,
      written: 1,
      fetched: 1,
      stayed_elsewhere: [],
    });
    useThreadStore.setState({
      channels: {
        "chan-1": {
          place: {
            spaceId: "space-1",
            projectId: "proj-1",
            channelId: "chan-1",
            agentId: "agent-1",
          },
          threads: [{ id: "thread-1", last_seq: 1, read_seq: 1, lease_user_id: "alice" }],
          loaded: true,
        },
      },
      threads: {
        "thread-1": {
          messages: [],
          live: {},
          queue: [],
          pins: [],
          loaded: true,
          hasOlder: false,
          error: "",
        },
      },
    } as never);

    handleThreadEvent({
      type: "agent_thread.lease",
      payload: { thread_id: "thread-1", conversation_id: "chan-1", user_id: "" },
    });

    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(mocks.pull).toHaveBeenCalledTimes(1);
    expect(useThreadFolderSync.getState().byThread["thread-1"]?.version).toBe(9);
  });

  it("formats sync tooltips cleanly without clutter", () => {
    const now = 1_000_000;
    expect(formatSyncTooltip(undefined, now)).toBe("Refresh folder");
    expect(
      formatSyncTooltip(
        { phase: "syncing", version: 1, lastSyncedAt: now, pendingPush: false },
        now,
      ),
    ).toBe("Syncing folder");
    expect(
      formatSyncTooltip(
        { phase: "pending", version: 1, lastSyncedAt: now, pendingPush: true },
        now,
      ),
    ).toBe("Unsynced — refresh folder");
    expect(
      formatSyncTooltip(
        { phase: "idle", version: 1, lastSyncedAt: now - 10_000, pendingPush: false },
        now,
      ),
    ).toBe("Synced just now");
    expect(
      formatSyncTooltip(
        { phase: "idle", version: 1, lastSyncedAt: now - 120_000, pendingPush: false },
        now,
      ),
    ).toBe("Synced 2m ago");
    expect(
      formatSyncTooltip(
        { phase: "idle", version: 1, lastSyncedAt: now - 7_200_000, pendingPush: false },
        now,
      ),
    ).toBe("Synced 2h ago");
  });
});
