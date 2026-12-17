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
    expect(useBottomBar.getState().start).toEqual(["usage", "server"]);
    expect(useBottomBar.getState().end).toEqual([
      "zoom",
      "awake",
      "blame",
      "resources",
      "ports",
      "machines",
      "floating",
      "shortcuts",
      "terminal",
      "activity",
      "attention",
    ]);
  });

  it("preserves custom actions mixed in with host indicators", async () => {
    const end = ["resources", "shortcuts", "terminal", "ports", "machines"];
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
      start: ["server", "nope", "server", "zoom"],
      end: ["zoom", "shortcuts"],
      known: [...bottomBarItemIds],
    });
    await useBottomBar.getState().load();
    const { start, end } = useBottomBar.getState();
    expect(start).toEqual(["server", "zoom"]);
    expect(end).toEqual(["shortcuts"]);
  });

  it("places a default item the person has never seen where it belongs", async () => {
    device.read.mockResolvedValue({
      start: [],
      end: ["shortcuts"],
      known: bottomBarItemIds.filter((id) => id !== "server" && id !== "zoom"),
    });
    await useBottomBar.getState().load();
    const { start, end } = useBottomBar.getState();
    expect(start).toEqual(["server"]);
    expect(end).toEqual(["zoom", "shortcuts"]);
  });

  it("adds the new status controls without restoring previously hidden items", async () => {
    device.read.mockResolvedValue({
      start: ["theme"],
      end: ["shortcuts"],
      known: bottomBarItemIds.filter((id) => id !== "terminal" && id !== "activity"),
    });
    await useBottomBar.getState().load();
    expect(useBottomBar.getState().start).toEqual(["theme"]);
    expect(useBottomBar.getState().end).toEqual(["shortcuts", "terminal", "activity"]);
  });

  it("upgrades the old shell without restoring hidden server and zoom controls", async () => {
    device.read.mockResolvedValue({
      start: [],
      end: ["shortcuts", "activity"],
      known: ["server", "shortcuts", "activity", "zoom", "terminal"],
    });
    await useBottomBar.getState().load();
    expect(useBottomBar.getState().start).toEqual(["usage"]);
    expect(useBottomBar.getState().end).toEqual([
      "awake",
      "blame",
      "resources",
      "ports",
      "machines",
      "floating",
      "shortcuts",
      "activity",
      "attention",
    ]);
  });

  it("keeps the bar it has when reading fails", async () => {
    device.read.mockRejectedValue(new Error("db closed"));
    await useBottomBar.getState().load();
    expect(useBottomBar.getState().end).toEqual(bottomBarDefaults.end);
  });

  it("saves a new arrangement and tells the other windows", async () => {
    device.update.mockResolvedValue(undefined);
    useBottomBar.getState().set({ start: ["search"], end: ["theme"] });
    expect(useBottomBar.getState().start).toEqual(["search"]);
    expect(useBottomBar.getState().end).toEqual(["theme"]);
    const [scope, fallback, next] = device.update.mock.calls[0]!;
    expect(scope).toBe("bottom-bar");
    expect(fallback()).toEqual(bottomBarDefaults);
    expect(next(undefined)).toMatchObject({ start: ["search"], end: ["theme"] });
    await flush();
    expect(device.announced).toEqual(["bottom-bar"]);
  });

  it("reloads what was saved when saving fails", async () => {
    device.update.mockRejectedValue(new Error("busy"));
    device.read.mockResolvedValue({ start: ["theme"], end: [], known: [...bottomBarItemIds] });
    useBottomBar.getState().set({ start: ["search"], end: [] });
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
