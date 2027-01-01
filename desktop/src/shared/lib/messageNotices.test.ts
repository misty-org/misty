import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as UiModule from "@misty-ui/desktop";

const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<typeof UiModule>()),
  notify: ui.notify,
}));

import {
  chatMuteId,
  noticesMuted,
  setMutedWithNotice,
  useMessageNotices,
  useMuted,
} from "./messageNotices";

const prefs = () => useMessageNotices.getState().value;

describe("which messages notify the person", () => {
  beforeEach(() => {
    ui.notify.mockReset();
    useMessageNotices.getState().set({
      spaces: "mentions",
      sound: true,
      badge: true,
      muted: [],
    });
  });
  afterEach(cleanup);

  it("mutes and unmutes a Space without listing it twice", () => {
    setMutedWithNotice("s1", true, "#x");
    setMutedWithNotice("s1", true, "#x");
    setMutedWithNotice("s2", true, "#x");
    expect(prefs().muted).toEqual(["s1", "s2"]);
    setMutedWithNotice("s1", false, "#x");
    expect(prefs().muted).toEqual(["s2"]);
  });

  it("names a chat's mute after its Space, everyone's chat when it has none", () => {
    expect(chatMuteId("s1", "c1")).toBe("s1/c1");
    expect(chatMuteId("s1")).toBe("s1/everyone");
  });

  it("is quiet for a muted Space or a muted chat in it", () => {
    const base = { ...prefs(), muted: ["s1", "s2/c9"] };
    expect(noticesMuted(base, "s1")).toBe(true);
    expect(noticesMuted(base, "s2")).toBe(false);
    expect(noticesMuted(base, "s2", "c9")).toBe(true);
    expect(noticesMuted(base, "s2", "c1")).toBe(false);
  });

  it("says what was muted and offers to undo it", () => {
    setMutedWithNotice("s1/c1", true, "#general");
    expect(prefs().muted).toContain("s1/c1");
    const notice = ui.notify.mock.calls[0]![0];
    expect(notice.message).toBe("Notifications off for #general");
    notice.action.onSelect();
    expect(prefs().muted).not.toContain("s1/c1");
    setMutedWithNotice("s1/c1", false, "#general");
    expect(ui.notify.mock.calls[1]![0].message).toBe("Notifications on for #general");
  });

  it("tells a chat whether its Space already mutes it, and toggles its own mute", () => {
    const { result } = renderHook(() => useMuted("s1", "s1/c1", "#design"));
    expect(result.current).toMatchObject({ muted: false, bySpace: false });
    act(() => result.current.toggle());
    expect(result.current.muted).toBe(true);
    act(() => setMutedWithNotice("s1", true, "#x"));
    expect(result.current.bySpace).toBe(true);
    act(() => setMutedWithNotice("s1/c1", false, "#x"));
    expect(result.current.muted).toBe(true);
  });

  it("reads stored choices defensively", async () => {
    localStorage.setItem(
      "misty.device:message-notices",
      JSON.stringify({ direct: false, spaces: "nope", sound: false, muted: ["a", 3] }),
    );
    vi.resetModules();
    const fresh = await import("./messageNotices");
    expect(fresh.useMessageNotices.getState().value).toEqual({
      spaces: "mentions",
      sound: false,
      badge: true,
      muted: ["a"],
      overrides: {},
      quietHours: expect.objectContaining({
        enabled: false,
        start: "22:00",
        end: "08:00",
      }),
    });
    localStorage.setItem("misty.device:message-notices", JSON.stringify({ spaces: "off" }));
    vi.resetModules();
    const off = await import("./messageNotices");
    expect(off.useMessageNotices.getState().value.spaces).toBe("off");
    localStorage.removeItem("misty.device:message-notices");
  });
});
