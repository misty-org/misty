import { renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./api", async (original) => ({
  ...(await original<object>()),
  presenceAPI: {
    statuses: vi.fn(),
    myStatus: vi.fn(),
    setMyStatus: vi.fn(),
  },
}));

import { useDoNotDisturb } from "@/shared/lib/do_not_disturb";
import { presenceAPI, type ChosenStatus } from "./api";
import { isDoNotDisturb, useMyPresence, useStatusStore } from "./status_store";

const api = vi.mocked(presenceAPI);

const inMinutes = (minutes: number) => new Date(Date.now() + minutes * 60_000).toISOString();

describe("status store", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
    vi.setSystemTime(new Date("2026-11-30T12:00:00Z"));
    api.setMyStatus.mockReset();
    api.statuses.mockReset();
    api.myStatus.mockReset();
    useStatusStore.setState({ byUser: {}, mine: { chosen: "online" }, idle: false });
    useDoNotDisturb.getState().set(false);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows a new status at once and sends only what changed", async () => {
    let answer!: (status: ChosenStatus) => void;
    api.setMyStatus.mockImplementation(
      () => new Promise<ChosenStatus>((resolve) => (answer = resolve)),
    );
    const saving = useStatusStore.getState().setMine({ chosen: "online", custom_text: "Lunch" });

    expect(useStatusStore.getState().mine).toEqual({ chosen: "online", custom_text: "Lunch" });
    expect(api.setMyStatus).toHaveBeenCalledWith({ chosen: "online", custom_text: "Lunch" }, [
      "custom_text",
    ]);

    answer({ chosen: "online", custom_text: "Lunch", custom_emoji: "🥪" });
    await saving;
    expect(useStatusStore.getState().mine.custom_emoji).toBe("🥪");
  });

  it("sends nothing when the status is unchanged", async () => {
    await useStatusStore.getState().setMine({ chosen: "online" });
    expect(api.setMyStatus).not.toHaveBeenCalled();
  });

  it("puts the old status back when saving fails", async () => {
    api.setMyStatus.mockRejectedValue(new Error("offline"));
    await expect(useStatusStore.getState().setMine({ chosen: "dnd" })).rejects.toThrow("offline");
    expect(useStatusStore.getState().mine).toEqual({ chosen: "online" });
    expect(useDoNotDisturb.getState().value).toBe(false);
    expect(isDoNotDisturb()).toBe(false);
  });

  it("turns on Do not disturb with the dnd status and off again", async () => {
    api.setMyStatus.mockImplementation(async (status) => status);
    await useStatusStore.getState().setMine({ chosen: "dnd" });
    expect(isDoNotDisturb()).toBe(true);
    expect(useDoNotDisturb.getState().value).toBe(true);

    await useStatusStore.getState().setMine({ chosen: "online" });
    expect(isDoNotDisturb()).toBe(false);
    expect(useDoNotDisturb.getState().value).toBe(false);
  });

  it("clears someone's custom status when it expires", async () => {
    useStatusStore.getState().receive({
      user_id: "ana",
      status: "online",
      custom_text: "In a meeting",
      custom_expires_at: inMinutes(30),
    });
    await vi.advanceTimersByTimeAsync(29 * 60_000);
    expect(useStatusStore.getState().byUser.ana?.custom_text).toBe("In a meeting");

    await vi.advanceTimersByTimeAsync(2 * 60_000);
    expect(useStatusStore.getState().byUser.ana).toMatchObject({
      status: "online",
      custom_text: undefined,
      custom_expires_at: null,
    });
  });

  it("keeps a newer custom status when an older one's time runs out", async () => {
    useStatusStore.getState().receive({
      user_id: "ana",
      status: "online",
      custom_text: "Short break",
      custom_expires_at: inMinutes(5),
    });
    useStatusStore.getState().receive({
      user_id: "ana",
      status: "online",
      custom_text: "Out today",
      custom_expires_at: inMinutes(120),
    });
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(useStatusStore.getState().byUser.ana?.custom_text).toBe("Out today");
  });

  it("clears my own custom status when it expires", async () => {
    useStatusStore.getState().receiveMine({
      chosen: "online",
      custom_text: "Focusing",
      custom_expires_at: inMinutes(60),
    });
    await vi.advanceTimersByTimeAsync(61 * 60_000);
    expect(useStatusStore.getState().mine).toMatchObject({
      chosen: "online",
      custom_text: undefined,
    });
  });

  it("loads everyone's status and mine together", async () => {
    api.statuses.mockResolvedValue([
      { user_id: "ana", status: "idle" },
      { user_id: "ben", status: "dnd" },
    ]);
    api.myStatus.mockResolvedValue({ chosen: "invisible" });
    await useStatusStore.getState().load();
    expect(Object.keys(useStatusStore.getState().byUser).sort()).toEqual(["ana", "ben"]);
    expect(useStatusStore.getState().mine.chosen).toBe("invisible");
  });

  it("shows invisible as offline, and idle only while online", () => {
    const presence = () => renderHook(() => useMyPresence()).result.current;
    useStatusStore.setState({ mine: { chosen: "online" }, idle: true });
    expect(presence()).toBe("idle");
    useStatusStore.setState({ mine: { chosen: "dnd" }, idle: true });
    expect(presence()).toBe("dnd");
    useStatusStore.setState({ mine: { chosen: "invisible" }, idle: false });
    expect(presence()).toBe("offline");
  });
});
