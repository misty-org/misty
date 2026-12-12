import { describe, expect, it } from "vitest";
import { channelLock, channelLockMarks, channelLockTitle } from "./channel_requirements";

describe("the channel lock", () => {
  it("locks an agent channel until its engine is installed and signed in", () => {
    expect(channelLock({ engine: "claude", engineState: "get" })).toEqual({
      kind: "engine-get",
      engine: "claude",
    });
    expect(channelLock({ engine: "claude", engineState: "sign-in" })).toEqual({
      kind: "engine-sign-in",
      engine: "claude",
    });
    expect(channelLock({ engine: "claude", engineState: "ready" })).toBeNull();
  });

  it("stays open while the engine is still being checked or the check failed", () => {
    expect(channelLock({ engine: "codex", engineState: "checking" })).toBeNull();
    expect(channelLock({ engine: "codex", engineState: "failed" })).toBeNull();
  });

  it("asks for nothing when the agent runs on no engine of its own", () => {
    expect(channelLock({ engine: "", engineState: "get" })).toBeNull();
  });

  it("sends the phone to a computer, since engines run only on computers", () => {
    expect(channelLock({ engine: "claude", engineState: "ready" }, "phone")).toEqual({
      kind: "phone",
      engine: "claude",
    });
  });

  it("locks every agent channel on the phone, even one whose engine it doesn't know", () => {
    expect(channelLock({ engine: "", engineState: "checking" }, "phone")).toEqual({
      kind: "phone",
      engine: "",
    });
  });

  it("locks the channel for a member outside the agent's Project, before anything else", () => {
    expect(
      channelLock({
        engine: "claude",
        engineState: "get",
        projectMember: false,
        projectName: "Harbor",
      }),
    ).toEqual({ kind: "project", engine: "claude", project: "Harbor" });
    expect(
      channelLock({ engine: "claude", engineState: "ready", projectMember: false }, "phone"),
    ).toEqual({ kind: "project", engine: "claude", project: "" });
    expect(channelLock({ engine: "claude", engineState: "ready", projectMember: true })).toBeNull();
    expect(channelLock({ engine: "claude", engineState: "ready" })).toBeNull();
  });

  it("says the member needs to be added to the Project, and shows only Misty's mark", () => {
    const named = { kind: "project", engine: "claude", project: "Harbor" } as const;
    expect(channelLockTitle(named, "Claude Code")).toBe(
      "You need to be added to Harbor to use this channel",
    );
    expect(channelLockTitle({ ...named, project: "" }, "Claude Code")).toBe(
      "You need to be added to this agent's Project to use this channel",
    );
    expect(channelLockMarks(named)).toEqual(["misty"]);
    expect(channelLockMarks({ kind: "engine-get", engine: "codex" })).toEqual([
      "misty",
      "engine:codex",
    ]);
    expect(channelLockMarks({ kind: "phone", engine: "" })).toEqual(["misty"]);
  });

  it("names the engine the person needs, and leaves it out when it isn't known", () => {
    expect(channelLockTitle({ kind: "phone", engine: "claude" }, "Claude Code")).toBe(
      "Send to a computer with Claude Code to use this channel",
    );
    expect(channelLockTitle({ kind: "phone", engine: "" }, "")).toBe(
      "Send to a computer to use this channel",
    );
    expect(channelLockTitle({ kind: "engine-sign-in", engine: "codex" }, "Codex")).toBe(
      "You must sign in to Codex to use this channel",
    );
  });
});
