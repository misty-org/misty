import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DevicePreferencesState } from "./setting_resolution";

const mocks = vi.hoisted(() => ({
  disk: new Map<string, unknown>(),
  apply: vi.fn(async (_values: unknown, _valid?: () => boolean) => {}),
  preview: vi.fn((_values: unknown) => {}),
}));
vi.mock("@/features/settings/preferences/use_settings_store", () => ({
  useSettingsStore: {
    getState: () => ({
      applyPreferenceValues: mocks.apply,
      previewPreferenceValues: mocks.preview,
    }),
    setState: vi.fn(),
  },
}));
vi.mock("./persistence", () => ({
  readState: async (scope: string) => ({ state: structuredClone(mocks.disk.get(scope) ?? null) }),
  mutateState: async (scope: string, seed: () => unknown, reduce: (s: unknown) => unknown) => {
    const next = reduce(structuredClone(mocks.disk.get(scope) ?? seed()));
    mocks.disk.set(scope, structuredClone(next));
    return next;
  },
}));

import { blockIfUnsaved, setSettingsStaging, useDevicePreferences as store } from "./store";
import { resolveSetting } from "./setting_resolution";
import { writeDevicePreference } from "./bridge";

const key = "agents.default_engine";
const saved = () => (mocks.disk.get("device") as DevicePreferencesState).values[key];
const shown = () => resolveSetting(store.getState().state!, key).value;

class FakeChannel {
  static all: FakeChannel[] = [];
  onmessage: (() => void) | null = null;
  posted: unknown[] = [];
  closed = false;
  constructor(readonly name: string) {
    FakeChannel.all.push(this);
  }
  postMessage(message: unknown) {
    this.posted.push(message);
  }
  close() {
    this.closed = true;
  }
}

async function setup() {
  mocks.disk.set("device", { version: 3, values: { [key]: "old" } });
  await store.getState().configure("device", {});
}

beforeEach(() => {
  store.getState().disconnect();
  mocks.disk.clear();
  vi.clearAllMocks();
  FakeChannel.all = [];
  vi.stubGlobal("BroadcastChannel", FakeChannel);
});

afterEach(() => {
  setSettingsStaging(false);
  store.getState().disconnect();
  vi.unstubAllGlobals();
});

describe("settings that wait for Save", () => {
  it("holds a staged edit until it is saved, then writes it to the device", async () => {
    await setup();
    setSettingsStaging(true);
    await store.getState().edit(key, "draft", { stage: true });
    expect(shown()).toBe("draft");
    expect(store.getState().dirty).toBe(true);
    expect(saved()).toBe("old");
    await store.getState().saveStaged();
    expect(saved()).toBe("draft");
    expect(store.getState().dirty).toBe(false);
  });

  it("puts the saved value back when staged edits are discarded", async () => {
    await setup();
    setSettingsStaging(true);
    await store.getState().edit(key, "draft", { stage: true });
    await store.getState().discardStaged();
    expect(shown()).toBe("old");
    expect(saved()).toBe("old");
    expect(store.getState().dirty).toBe(false);
  });

  it("isn't dirty once an edit is put back to how it was", async () => {
    await setup();
    setSettingsStaging(true);
    await store.getState().edit(key, "draft", { stage: true });
    await store.getState().edit(key, "old", { stage: true });
    expect(store.getState().dirty).toBe(false);
  });

  it("asks for attention instead of leaving with unsaved edits", async () => {
    await setup();
    expect(blockIfUnsaved()).toBe(false);
    setSettingsStaging(true);
    await store.getState().edit(key, "draft", { stage: true });
    const before = store.getState().attention;
    expect(blockIfUnsaved()).toBe(true);
    expect(store.getState().attention).toBe(before + 1);
  });

  it("drops unsaved staged edits when staging ends", async () => {
    await setup();
    setSettingsStaging(true);
    await store.getState().edit(key, "draft", { stage: true });
    setSettingsStaging(false);
    await vi.waitFor(() => expect(shown()).toBe("old"));
  });

  it("saves at once when staging is off", async () => {
    await setup();
    await store.getState().edit(key, "now", { stage: true });
    expect(saved()).toBe("now");
  });
});

describe("settings shared between windows", () => {
  it("tells other windows when a setting changed, and picks up theirs", async () => {
    await setup();
    const [channel] = FakeChannel.all;
    expect(channel!.name).toBe("misty:profile-state:device");
    await store.getState().edit(key, "mine");
    expect(channel!.posted).toEqual(["changed"]);
    mocks.disk.set("device", { version: 3, values: { [key]: "theirs" } });
    channel!.onmessage!();
    await vi.waitFor(() => expect(shown()).toBe("theirs"));
  });

  it("closes the old channel when the scope changes", async () => {
    await setup();
    await store.getState().configure("other", {});
    expect(FakeChannel.all[0]!.closed).toBe(true);
  });

  it("writes through the shared writer once ready, and refuses edits before", async () => {
    await expect(store.getState().edit(key, "x")).rejects.toThrow("Settings are still loading");
    await setup();
    await writeDevicePreference(key, "via bridge");
    expect(saved()).toBe("via bridge");
  });
});
