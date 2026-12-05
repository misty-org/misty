import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { avatarOutline, readAvatarDecoration } from "./avatar_decoration";
import { avatarColorClass, avatarTone } from "./avatar_palette";
import { confirmAction, useConfirmRequest } from "./confirm_action";
import { createDeviceSettingMap } from "./device_setting_map";
import { openExploreEvent, requestOpenExplore } from "./open_explore";
import { openRouteEvent, requestOpenRoute } from "./open_route";
import { personInitials } from "./person_initials";
import { personColor, personTone } from "./person_tone";
import { runtimeProperty } from "./runtime_property";
import { useScopedSearch } from "./scoped_search";

afterEach(cleanup);

describe("a person's face", () => {
  it("takes up to two initials, or a question mark with no name", () => {
    expect(personInitials("ana maria lopez")).toBe("AM");
    expect(personInitials("  sam ")).toBe("S");
    expect(personInitials(null)).toBe("?");
    expect(personInitials("")).toBe("?");
  });

  it("keeps the same tone for the same person", () => {
    expect(personTone("user-1")).toBe(personTone("user-1"));
    expect(personColor("user-1")).toBe(`var(--color-tone-${personTone("user-1")})`);
    const tones = new Set(Array.from({ length: 40 }, (_, i) => personTone(`u${i}`)));
    expect(tones.size).toBeGreaterThan(3);
    expect(avatarColorClass("ana")).toBe(`bg-avatar-${avatarTone("ana")}`);
  });

  it("reads only a proper outline color from a stored decoration", () => {
    expect(readAvatarDecoration({ outline: "#AABBCC" })).toEqual({ outline: "#AABBCC" });
    expect(readAvatarDecoration({ outline: "red" })).toEqual({});
    expect(readAvatarDecoration("x")).toEqual({});
    expect(avatarOutline(null)).toBeUndefined();
    expect(avatarOutline({ outline: "#000000" })).toBe("#000000");
  });
});

describe("asking the person to confirm", () => {
  it("resolves with their answer and declines an earlier question left open", async () => {
    const first = confirmAction("Leave the call?");
    expect(useConfirmRequest.getState().request).toMatchObject({
      title: "Are you sure?",
      message: "Leave the call?",
    });
    const second = confirmAction("Remove Ana?", "Remove member");
    await expect(first).resolves.toBe(false);
    expect(useConfirmRequest.getState().request?.title).toBe("Remove member");
    useConfirmRequest.getState().request!.answer(true);
    await expect(second).resolves.toBe(true);
    expect(useConfirmRequest.getState().request).toBeNull();
  });
});

describe("asking the window to open a place", () => {
  it("announces Explore's tab and the app to show", () => {
    const seen = vi.fn();
    window.addEventListener(openExploreEvent, seen);
    requestOpenExplore("apps", "excalidraw");
    requestOpenExplore("skills");
    window.removeEventListener(openExploreEvent, seen);
    expect(seen.mock.calls.map(([event]) => (event as CustomEvent).detail)).toEqual([
      { tab: "apps", app: "excalidraw" },
      { tab: "skills" },
    ]);
  });

  it("announces a route to open", () => {
    const seen = vi.fn();
    window.addEventListener(openRouteEvent, seen);
    requestOpenRoute("/settings");
    window.removeEventListener(openRouteEvent, seen);
    expect((seen.mock.calls[0]![0] as CustomEvent).detail).toEqual({
      route: "/settings",
      newTab: false,
    });
  });

  it("counts each scoped search it opens", () => {
    const before = useScopedSearch.getState().nonce;
    const scope = { label: "Files", placeholder: "Search files", search: () => [] };
    useScopedSearch.getState().open(scope);
    expect(useScopedSearch.getState()).toMatchObject({ request: scope, nonce: before + 1 });
  });
});

describe("a property read only when it is asked for", () => {
  it("leaves the target's own and React's well-known keys alone", () => {
    const read = vi.fn(() => "late");
    const target = { here: 1 };
    expect(runtimeProperty(target, "here", read)).toBe(1);
    expect(runtimeProperty(target, "then", read)).toBeUndefined();
    expect(runtimeProperty(target, Symbol.iterator, read)).toBeUndefined();
    expect(read).not.toHaveBeenCalled();
    expect(runtimeProperty(target, "other", read)).toBe("late");
  });
});

describe("a map of settings kept on this device", () => {
  it("keeps entries by key, updates them and drops the oldest past its limit", () => {
    const map = createDeviceSettingMap<number>({
      scope: `test-map-${Math.random()}`,
      normalize: (stored) => (typeof stored === "number" ? stored : undefined),
      limit: 2,
    });
    expect(map.get("a")).toBeUndefined();
    map.set("a", 1);
    map.set("a", (current) => (current ?? 0) + 1);
    expect(map.get("a")).toBe(2);
    map.set("b", 3);
    map.set("c", 4);
    expect(map.get("a")).toBeUndefined();
    expect(map.get("c")).toBe(4);
    map.set("c", undefined);
    expect(map.get("c")).toBeUndefined();
    expect(map.get("constructor")).toBeUndefined();
  });

  it("reads stored entries and skips the ones it can't use", () => {
    const scope = `test-map-stored-${Math.random()}`;
    localStorage.setItem(`misty.device:${scope}`, JSON.stringify({ a: 1, b: "x" }));
    const map = createDeviceSettingMap<number>({
      scope,
      normalize: (stored) => (typeof stored === "number" ? stored : undefined),
    });
    expect(map.get("a")).toBe(1);
    expect(map.get("b")).toBeUndefined();
    const broken = `test-map-broken-${Math.random()}`;
    localStorage.setItem(`misty.device:${broken}`, JSON.stringify([1, 2]));
    expect(
      createDeviceSettingMap<number>({ scope: broken, normalize: () => 1 }).get("0"),
    ).toBeUndefined();
  });

  it("re-renders the one entry a component follows", () => {
    const map = createDeviceSettingMap<string>({
      scope: `test-map-hook-${Math.random()}`,
      normalize: (stored) => (typeof stored === "string" ? stored : undefined),
    });
    const { result, rerender } = renderHook(({ key }) => map.useEntry(key), {
      initialProps: { key: "a" as string | undefined },
    });
    expect(result.current).toBeUndefined();
    act(() => map.set("a", "open"));
    expect(result.current).toBe("open");
    rerender({ key: undefined });
    expect(result.current).toBeUndefined();
  });
});
