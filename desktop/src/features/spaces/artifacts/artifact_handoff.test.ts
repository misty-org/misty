import { afterEach, expect, it, vi } from "vitest";
import { peekArtifact, peekArtifactBytes, seedArtifact, seedArtifacts } from "./artifact_handoff";
import type { Artifact } from "./artifact_types";

afterEach(() => {
  vi.useRealTimers();
});

it("expires unread files without removing a refreshed handoff or leaving timers running", () => {
  vi.useFakeTimers();
  const start = Date.now();
  const first = { space_id: "space", id: "first" } as Artifact;
  const second = { space_id: "space", id: "second" } as Artifact;
  seedArtifacts([first, second]);
  seedArtifact(first, new Uint8Array([1]));
  vi.advanceTimersByTime(30_000);
  const fresh = new Uint8Array([2]);
  seedArtifact(first, fresh);
  expect(vi.getTimerCount()).toBe(2);
  vi.advanceTimersByTime(31_000);
  expect(peekArtifactBytes("space", first.id)).toBe(fresh);
  vi.advanceTimersByTime(60_000);
  expect(peekArtifact("space", first.id)).toBe(first);
  expect(vi.getTimerCount()).toBe(1);
  vi.advanceTimersByTime(30_000);
  expect(vi.getTimerCount()).toBe(0);
  // Rewind so lazy expiration on read cannot mask a missed eviction.
  vi.setSystemTime(start);
  expect(peekArtifactBytes("space", first.id)).toBeNull();
  expect(peekArtifact("space", first.id)).toBeNull();
  expect(peekArtifact("space", second.id)).toBeNull();
});
