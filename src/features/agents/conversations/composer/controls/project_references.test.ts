// T3 Code composerPullRequestMatches.test.ts and pullRequestComposerTrigger.ts, 3230a8a3.
import { renderHook, cleanup, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, it, expect, vi } from "vitest";
import { useThreadStore, type ThreadEntry } from "@/features/agents/channel-threads/thread_store";
import { matchLinkedPullRequests, useProjectReferences } from "./project_references";
import { triggerAt } from "./composer_triggers";
import { place, row, scope } from "./thread_fixtures.test_helpers";
const api = vi.hoisted(() => ({ projects: vi.fn(), generation: 1 }));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => "me",
  readAPISessionGeneration: () => api.generation,
  isAPISignedOut: () => false,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  spaceWindow: () => ({ spaceId: "personal" }),
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", async (original) => ({
  ...(await original<object>()),
  spaceProjects: api.projects,
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/mobile", () => ({ isMobileApp: () => false }));
const project = {
  id: "p",
  role: "member" as const,
  key: "APP",
  name: "Build @it",
  space_id: "personal",
  repository_url: "git@github.com:org/main.git",
};
const current = { ...place, projectId: "p" };
const messages = [
  "https://github.com/org/main/pull/23",
  "https://github.com/org/main/pull/2",
  "https://github.com/org/other/pull/21",
  "https://github.com/org/main/pull/22?token=value",
  "https://github.com/org/main/pull/2",
  "https://evil.example/org/main/pull/21",
].map((text, i) => ({ text, row: { thread_id: "active", kind: "person", id: String(i) } }));
const entry = { messages, loaded: true, place: current } as unknown as ThreadEntry;
beforeEach(() => {
  api.generation = 1;
  api.projects.mockReset().mockResolvedValue({ projects: [project] });
  useThreadStore.setState({
    threads: { active: entry },
    channels: {
      chat: {
        place: current,
        loaded: true,
        threads: [row("active", "Main")],
        referenceSession: { accountId: "me", generation: 1 },
        titles: {},
      },
    },
  });
});
afterEach(() => {
  cleanup();
  useThreadStore.setState({ threads: {}, channels: {} });
});

it("matches a project-bound linked PR number, prefers exact hits and ignores queries and other repositories", () => {
  expect(matchLinkedPullRequests(project, entry, "2", false).map((item) => item.number)).toEqual([
    2, 23,
  ]);
  expect(matchLinkedPullRequests(project, entry, "002", false).map((item) => item.number)).toEqual([
    2,
  ]);
  expect(matchLinkedPullRequests(project, entry, "2", true)).toEqual([]);
  expect(triggerAt("Compare #23", 11)).toEqual({ kind: "pull", query: "23", start: 8, end: 11 });
  expect(triggerAt("Compare #23", 10)).toBeUndefined();
  expect(triggerAt("A#12", 4)).toBeUndefined();
  expect(triggerAt("!23", 3)?.kind).toBe("prompt");
});
it("keeps an explicit project reference scoped and rejects a stale session at selection time", async () => {
  const { result } = renderHook(() =>
    useProjectReferences(triggerAt("@project", 8), scope, current),
  );
  await waitFor(() => expect(result.current.matches[0]?.insert).toBe("Project “Build it” (APP) "));
  expect(api.projects).toHaveBeenCalledExactlyOnceWith("personal");
  expect(result.current.matches[0]?.current()).toBe(true);
  api.generation++;
  expect(result.current.matches[0]?.current()).toBe(false);
});
it("does not load a different channel's metadata, or offer a link for an unconfirmed project", async () => {
  const { result, rerender } = renderHook(
    (where) => useProjectReferences(triggerAt("#2", 2), scope, where),
    { initialProps: { ...current, channelId: "other" } },
  );
  expect(api.projects).not.toHaveBeenCalled();
  api.projects.mockResolvedValue({ projects: [{ ...project, space_id: "another" }] });
  rerender(current);
  await waitFor(() => expect(result.current.pending).toBe(false));
  expect(result.current.matches).toEqual([]);
});
