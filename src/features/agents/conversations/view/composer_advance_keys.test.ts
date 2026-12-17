import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useSettingsStore } from "@/features/settings/preferences/use_settings_store";
import { hydrateShortcutsSnapshot } from "@/native/settings_plugins";
import { advanceBinding } from "./composer_advance_keys";

const platform = vi.hoisted(() => ({ current: "macos" as "macos" | "windows" }));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(async () => {}) }));
vi.mock("@/shared/shortcuts/bindings", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  detectShortcutPlatform: () => platform.current,
}));

const bind = (overrides: { commandId: string; primary: string | null }[] = []) =>
  useSettingsStore.setState({ shortcuts: hydrateShortcutsSnapshot({ path: "test", overrides }) });
beforeEach(() => {
  platform.current = "macos";
  bind();
});
afterEach(() => useSettingsStore.setState({ shortcuts: null }));
function key(extra: KeyboardEventInit = {}) {
  return new KeyboardEvent("keydown", {
    key: "Enter",
    code: "Enter",
    metaKey: platform.current === "macos",
    ctrlKey: platform.current === "windows",
    ...extra,
  });
}

it.each(["macos", "windows"] as const)(
  "preserves send preference and chooses the correct %s context",
  (os) => {
    platform.current = os;
    bind();
    expect(advanceBinding(key(), true, false)).toBe("composer.sendBackground");
    expect(advanceBinding(key({ altKey: true }), true, false)).toBe("composer.sendBackground");
    expect(advanceBinding(key({ altKey: true }), false, true)).toBe("composer.sendAndNewThread");
    expect(advanceBinding(key(), false, false)).toBe("composer.sendAndNextThread");
    expect(advanceBinding(key(), false, true)).toBeUndefined();
    expect(advanceBinding(key({ shiftKey: true }), false, true)).toBe("composer.sendAndNextThread");
    expect(advanceBinding(key({ shiftKey: true }), true, true)).toBe("composer.sendBackground");
    expect(advanceBinding(key({ shiftKey: true }), false, false)).toBeUndefined();
    expect(advanceBinding(key({ repeat: true }), true, false)).toBeUndefined();
    expect(advanceBinding(key({ isComposing: true }), false, false)).toBeUndefined();
  },
);
it("respects remaps, unbound commands and draft-only device choice", () => {
  const letter = { key: "u", code: "KeyU", altKey: true };
  expect(advanceBinding(key(letter), true, false)).toBeUndefined();
  bind([
    { commandId: "composer.sendAndNewThread", primary: "Cmd+Option+U" },
    { commandId: "composer.sendAndNextThread", primary: null },
  ]);
  expect(advanceBinding(key(letter), false, false)).toBe("composer.sendAndNewThread");
  expect(advanceBinding(key({ altKey: true }), false, false)).toBeUndefined();
  expect(advanceBinding(key(), false, false)).toBeUndefined();
  bind([{ commandId: "composer.cycleHost", primary: "Cmd+Option+U" }]);
  expect(advanceBinding(key(letter), true, false)).toBe("composer.cycleHost");
  expect(advanceBinding(key(letter), false, false)).toBeUndefined();
});
