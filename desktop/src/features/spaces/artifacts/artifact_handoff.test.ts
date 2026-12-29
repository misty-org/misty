import { afterEach, expect, it, vi } from "vitest";
import {
  fetchArtifactBytesCached,
  peekArtifact,
  peekArtifactBytes,
  refreshHandoff,
  seedArtifact,
  seedArtifacts,
} from "./artifact_handoff";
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

it("never opens a file as it was before somebody saved it again", async () => {
  const at = (current_version: number, name = "Plan.docx") =>
    ({ space_id: "space", id: "saved", name, current_version }) as Artifact;
  seedArtifact(at(1), new Uint8Array([1]));
  refreshHandoff(at(1, "Renamed.docx"));
  expect(peekArtifactBytes("space", "saved")).toEqual(new Uint8Array([1]));
  expect(peekArtifact("space", "saved")?.name).toBe("Renamed.docx");

  refreshHandoff(at(2));
  expect(peekArtifactBytes("space", "saved")).toBeNull();
  expect(peekArtifact("space", "saved")?.current_version).toBe(2);

  // A read that began before the save is answered, and not kept.
  let answer!: (bytes: Uint8Array) => void;
  const older = fetchArtifactBytesCached(
    "space",
    "saved",
    () => new Promise((resolve) => (answer = resolve)),
  );
  refreshHandoff(at(3));
  const newer = fetchArtifactBytesCached("space", "saved", async () => new Uint8Array([3]));
  answer(new Uint8Array([2]));
  expect(await older).toEqual(new Uint8Array([2]));
  expect(await newer).toEqual(new Uint8Array([3]));
  expect(peekArtifactBytes("space", "saved")).toEqual(new Uint8Array([3]));
});
