import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeDeviceSettings, settleDeviceSettings } from "@/tests/fake_device_settings";

const native = vi.hoisted(() => ({
  current: undefined as unknown as ReturnType<typeof fakeDeviceSettings>,
}));
vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: (command: string, args?: Record<string, unknown>) => native.current.invoke(command, args),
}));

import {
  archiveBuildThread,
  autoTitleFromPrompt,
  buildThreadPath,
  buildThreadRouteId,
  createBuildThread,
  getBuildThreadsState,
  removeBuildThread,
  removeThreadsForFolder,
  restoreBuildThread,
  updateBuildThread,
} from "./build_threads";
import { branchNameFromPrompt } from "./worktrees";

const scope = JSON.stringify(["me", "personal", "win-1", "global"]);

beforeEach(() => {
  localStorage.clear();
  native.current = fakeDeviceSettings();
});
afterEach(() => localStorage.clear());

describe("build_threads", () => {
  it("parses thread IDs from /build and /work routes", () => {
    const route = buildThreadPath("bthr_abcd1234");
    expect(route).toBe("/build?thread=bthr_abcd1234");
    expect(buildThreadRouteId(route)).toBe("bthr_abcd1234");
    expect(buildThreadRouteId("/work?thread=bthr_abcd1234")).toBe("bthr_abcd1234");
    expect(buildThreadRouteId("/tasks?thread=bthr_abcd1234")).toBeUndefined();
  });

  it("creates, updates, archives, restores, and removes threads cleanly", async () => {
    const thread = createBuildThread(scope, {
      folderId: "repo-1",
      folderPath: "/tmp/demo",
      worktreeMode: "worktree",
      engine: "claude",
    });
    expect(thread.title).toBe("New thread");
    expect(thread.checkoutPath).toBe("/tmp/demo");
    expect(thread.started).toBe(false);
    expect(getBuildThreadsState(scope).lastThreadId).toBe(thread.id);
    expect(getBuildThreadsState(scope).lastEngine).toBe("claude");

    updateBuildThread(scope, thread.id, {
      started: true,
      checkoutPath: "/tmp/demo/.worktrees/build-fix",
      worktreeBranch: "build/fix",
      title: autoTitleFromPrompt("Fix login redirect\nmore details"),
    });
    const updated = getBuildThreadsState(scope).threads.find((t) => t.id === thread.id);
    expect(updated?.title).toBe("Fix login redirect");
    expect(updated?.checkoutPath).toBe("/tmp/demo/.worktrees/build-fix");
    expect(updated?.worktreeBranch).toBe("build/fix");

    archiveBuildThread(scope, thread.id);
    expect(getBuildThreadsState(scope).threads[0]?.archived).toBe(true);

    restoreBuildThread(scope, thread.id);
    expect(getBuildThreadsState(scope).threads[0]?.archived).toBe(false);

    removeBuildThread(scope, thread.id);
    expect(getBuildThreadsState(scope).threads).toHaveLength(0);
    await settleDeviceSettings();
  });

  it("removes all threads for a removed folder", () => {
    createBuildThread(scope, { folderId: "repo-a", folderPath: "/tmp/a" });
    const kept = createBuildThread(scope, { folderId: "repo-b", folderPath: "/tmp/b" });
    removeThreadsForFolder(scope, "repo-a");
    expect(getBuildThreadsState(scope).threads.map((t) => t.id)).toEqual([kept.id]);
  });

  it("generates safe git branch names from prompts", () => {
    const branch = branchNameFromPrompt("Fix OAuth callback / token refresh!");
    expect(branch).toMatch(/^build\/fix-oauth-callback-token-refresh-[a-z0-9]{4}$/);
  });
});
