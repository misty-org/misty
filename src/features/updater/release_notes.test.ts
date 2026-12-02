import { beforeEach, describe, expect, it } from "vitest";
import { compareVersions, rememberReleaseNotes, takeReleaseNotes } from "./release_notes";

beforeEach(() => localStorage.clear());

describe("what's new after an update", () => {
  it("shows an update's notes once, on the first launch of that version", () => {
    takeReleaseNotes("1.2.0");
    rememberReleaseNotes({ version: "v1.3.0", date: "2026-11-30", body: "  Faster chats  " });
    expect(takeReleaseNotes("1.3.0")).toEqual({
      version: "1.3.0",
      date: "2026-11-30",
      notes: "Faster chats",
    });
    expect(takeReleaseNotes("1.3.0")).toBeNull();
  });

  it("keeps the notes until the update they belong to is running", () => {
    takeReleaseNotes("1.2.0");
    rememberReleaseNotes({ version: "1.3.0", body: "New" });
    expect(takeReleaseNotes("1.2.0")).toBeNull();
    expect(takeReleaseNotes("1.3.0")?.notes).toBe("New");
  });

  it("drops notes for a version older than the one now running", () => {
    rememberReleaseNotes({ version: "1.3.0", body: "Old news" });
    expect(takeReleaseNotes("1.4.0")).toBeNull();
    expect(takeReleaseNotes("1.3.0")).toBeNull();
  });

  it("shows nothing when going back to a version already seen", () => {
    takeReleaseNotes("2.0.0");
    rememberReleaseNotes({ version: "1.9.0", body: "Notes" });
    expect(takeReleaseNotes("1.9.0")).toBeNull();
  });

  it("forgets pending notes when an update brings none", () => {
    takeReleaseNotes("1.0.0");
    rememberReleaseNotes({ version: "1.1.0", body: "Something" });
    rememberReleaseNotes({ version: "1.1.0", body: "   " });
    expect(takeReleaseNotes("1.1.0")).toBeNull();
  });

  it("shows notes on a fresh install of that version", () => {
    rememberReleaseNotes({ version: "1.0.0", body: "Welcome" });
    expect(takeReleaseNotes("v1.0.0")).toMatchObject({ notes: "Welcome", date: null });
  });

  it("ignores saved notes it can't read, and an empty version", () => {
    localStorage.setItem("misty.updater.pendingReleaseNotes:v1", "{not json");
    expect(takeReleaseNotes("1.0.0")).toBeNull();
    localStorage.setItem("misty.updater.pendingReleaseNotes:v1", JSON.stringify({ version: 1 }));
    expect(takeReleaseNotes("1.0.1")).toBeNull();
    expect(takeReleaseNotes("  ")).toBeNull();
  });

  it("shows a beta's notes after updating from an earlier beta", () => {
    takeReleaseNotes("0.1.0-beta.1");
    rememberReleaseNotes({ version: "0.1.0-beta.2", body: "Gemini CLI at setup" });
    expect(takeReleaseNotes("0.1.0-beta.2")).toMatchObject({ notes: "Gemini CLI at setup" });
    takeReleaseNotes("0.1.0-beta.10");
    expect(takeReleaseNotes("0.1.0-beta.2")).toBeNull();
  });
});

describe("comparing versions", () => {
  it("orders betas before their release, by number", () => {
    expect(compareVersions("0.1.0-beta.2", "0.1.0-beta.1")).toBe(1);
    expect(compareVersions("0.1.0-beta.10", "0.1.0-beta.9")).toBe(1);
    expect(compareVersions("0.1.0", "0.1.0-beta.9")).toBe(1);
    expect(compareVersions("0.1.0-beta.1", "0.1.0-beta.1")).toBe(0);
    expect(compareVersions("0.2.0-beta.1", "0.1.0")).toBe(1);
    expect(compareVersions("v1.0.0", "1.0.0")).toBe(0);
  });
});
