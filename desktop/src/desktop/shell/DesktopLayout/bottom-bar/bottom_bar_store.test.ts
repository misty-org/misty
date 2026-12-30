import { beforeEach, describe, expect, it, vi } from "vitest";

const device = vi.hoisted(() => ({
  stored: null as unknown,
  read: vi.fn(),
  update: vi.fn(),
  announced: [] as string[],
  listeners: new Map<string, () => void>(),
}));

vi.mock("@/features/agents", () => ({
  readDeviceState: (scope: string) => device.read(scope),
  updateDeviceState: (
    scope: string,
    fallback: () => unknown,
    next: (current: unknown) => unknown,
  ) => device.update(scope, fallback, next),
}));

vi.mock("@/shared/lib/device_setting", () => ({
  announceDeviceSetting: (scope: string) => device.announced.push(scope),
  onDeviceSettingChange: (scope: string, listener: () => void) =>
    device.listeners.set(scope, listener),
}));

const { bottomBarDefaults, bottomBarItemIds, useBottomBar } = await import("./bottom_bar_store");

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("the bottom bar's layout", () => {
  beforeEach(() => {
    device.read.mockReset();
    device.update.mockReset();
    device.announced.length = 0;
    useBottomBar.setState({ ...bottomBarDefaults });
  });

  it("starts with the default items", () => {
    expect(useBottomBar.getState().start).toEqual(["usage"]);
    expect(useBottomBar.getState().end).toEqual([
      "zoom",
      "permissions",
      "devices",
      "server-status",
    ]);
  });

  it("preserves custom actions mixed in with host indicators", async () => {
    const end = ["resources", "shortcuts", "machines"];
    device.read.mockResolvedValue({ start: ["usage"], end, known: [...bottomBarItemIds] });
    await useBottomBar.getState().load();
    expect(useBottomBar.getState().end).toEqual(end);
  });

  it("keeps the defaults when nothing is stored", async () => {
    device.read.mockResolvedValue(null);
    await useBottomBar.getState().load();
    expect(useBottomBar.getState().start).toEqual(bottomBarDefaults.start);
  });

  it("drops unknown and repeated items and keeps an item on one side only", async () => {
    device.read.mockResolvedValue({
      start: ["presence", "server", "presence", "zoom"],
      end: ["zoom", "shortcuts"],
      known: [...bottomBarItemIds],
    });
    await useBottomBar.getState().load();
    const { start, end } = useBottomBar.getState();
    expect(start).toEqual(["presence", "zoom"]);
    expect(end).toEqual(["shortcuts"]);
  });

  it("places a default item the person has never seen where it belongs", async () => {
    device.read.mockResolvedValue({
      start: [],
      end: ["permissions"],
      known: bottomBarItemIds.filter((id) => id !== "usage" && id !== "zoom"),
    });
    await useBottomBar.getState().load();
    const { start, end } = useBottomBar.getState();
    expect(start).toEqual(["usage"]);
    expect(end).toEqual(["zoom", "permissions"]);
  });

  it("adds newly introduced default controls without restoring previously hidden items", async () => {
    device.read.mockResolvedValue({
      start: ["theme"],
      end: ["zoom"],
      known: bottomBarItemIds.filter((id) => id !== "server-status"),
    });
    await useBottomBar.getState().load();
    expect(useBottomBar.getState().start).toEqual(["theme"]);
    expect(useBottomBar.getState().end).toEqual(["zoom", "server-status"]);
  });

  it("upgrades the old shell by dropping its left server item and placing Server on the right", async () => {
    device.read.mockResolvedValue({
      start: ["server"],
      end: ["shortcuts", "activity"],
      known: ["server", "shortcuts", "activity", "zoom", "floating", "terminal"],
    });
    await useBottomBar.getState().load();
    expect(useBottomBar.getState().start).toEqual(["usage"]);
    expect(useBottomBar.getState().end).toEqual([
      "shortcuts",
      "permissions",
      "devices",
      "server-status",
    ]);
  });

  it("keeps the bar it has when reading fails", async () => {
    device.read.mockRejectedValue(new Error("db closed"));
    await useBottomBar.getState().load();
    expect(useBottomBar.getState().end).toEqual(bottomBarDefaults.end);
  });

  it("saves a new arrangement and tells the other windows", async () => {
    device.update.mockResolvedValue(undefined);
    useBottomBar.getState().set({ start: ["presence"], end: ["theme"] });
    expect(useBottomBar.getState().start).toEqual(["presence"]);
    expect(useBottomBar.getState().end).toEqual(["theme"]);
    const [scope, fallback, next] = device.update.mock.calls[0]!;
    expect(scope).toBe("bottom-bar");
    expect(fallback()).toEqual(bottomBarDefaults);
    expect(next(undefined)).toMatchObject({ start: ["presence"], end: ["theme"] });
    await flush();
    expect(device.announced).toEqual(["bottom-bar"]);
  });

  it("reloads what was saved when saving fails", async () => {
    device.update.mockRejectedValue(new Error("busy"));
    device.read.mockResolvedValue({ start: ["theme"], end: [], known: [...bottomBarItemIds] });
    useBottomBar.getState().set({ start: ["presence"], end: [] });
    await flush();
    await flush();
    expect(useBottomBar.getState().start).toEqual(["theme"]);
  });

  it("puts the defaults back on reset", () => {
    device.update.mockResolvedValue(undefined);
    useBottomBar.getState().set({ start: [], end: [] });
    useBottomBar.getState().reset();
    expect(useBottomBar.getState().start).toEqual(bottomBarDefaults.start);
    expect(useBottomBar.getState().end).toEqual(bottomBarDefaults.end);
  });

  it("reloads when another window changes the bar", async () => {
    device.read.mockResolvedValue({ start: ["theme"], end: [], known: [...bottomBarItemIds] });
    device.listeners.get("bottom-bar")!();
    await flush();
    expect(useBottomBar.getState().start).toEqual(["theme"]);
  });
});
