import { beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  read: vi.fn(),
  update: vi.fn(),
  announce: vi.fn(),
  listeners: [] as (() => void)[],
}));
vi.mock("./folders/device_state", () => ({ readDeviceState: m.read, updateDeviceState: m.update }));
vi.mock("@/shared/lib/device_setting", () => ({
  announceDeviceSetting: m.announce,
  onDeviceSettingChange: (_scope: string, listener: () => void) => m.listeners.push(listener),
  createDeviceSetting: () => ({}),
}));

import { railItemIds, useRailLayout } from "./rail_layout_store";

beforeEach(() => {
  m.read.mockReset();
  m.update.mockReset().mockResolvedValue(undefined);
  m.announce.mockReset();
  useRailLayout.setState({ order: [...railItemIds], hidden: [] });
});

describe("rail layout", () => {
  it("loads the saved order, dropping unknown items and putting new ones after their neighbour", async () => {
    m.read.mockResolvedValue({
      order: ["files", "bogus", "session", "files"],
      hidden: ["memory", "nope"],
    });
    await useRailLayout.getState().load();
    const { order, hidden } = useRailLayout.getState();
    expect(order.slice(0, 5)).toEqual(["new-task", "goal", "memory", "pinned", "files"]);
    expect(order).toHaveLength(railItemIds.length);
    expect(new Set(order)).toEqual(new Set(railItemIds));
    expect(hidden).toEqual(["memory"]);
  });

  it("keeps the defaults when nothing was saved or the read fails", async () => {
    m.read.mockResolvedValue(null);
    await useRailLayout.getState().load();
    expect(useRailLayout.getState().order).toEqual([...railItemIds]);
    m.read.mockRejectedValue(new Error("no"));
    await useRailLayout.getState().load();
    expect(useRailLayout.getState().order).toEqual([...railItemIds]);
  });

  it("saves a new layout and tells other windows", async () => {
    useRailLayout.getState().set({ order: ["browser", ...railItemIds], hidden: ["goal"] });
    expect(useRailLayout.getState().order[0]).toBe("browser");
    expect(useRailLayout.getState().hidden).toEqual(["goal"]);
    await vi.waitFor(() => expect(m.announce).toHaveBeenCalledWith("context-rail"));
    const [, seed, change] = m.update.mock.calls[0]!;
    expect(seed().order).toEqual([...railItemIds]);
    expect(change().hidden).toEqual(["goal"]);
  });

  it("ignores a stale load once the layout changed, and reloads when a save fails", async () => {
    let finish: (value: unknown) => void = () => undefined;
    m.read.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
    const loading = useRailLayout.getState().load();
    m.update.mockRejectedValueOnce(new Error("conflict"));
    m.read.mockResolvedValue({ order: [], hidden: ["terminal"] });
    useRailLayout.getState().reset();
    finish({ order: ["goal"], hidden: ["goal"] });
    await loading;
    await vi.waitFor(() => expect(useRailLayout.getState().hidden).toEqual(["terminal"]));
  });

  it("reloads when another window changes it", async () => {
    m.read.mockResolvedValue({ order: [], hidden: ["steps"] });
    m.listeners.forEach((listener) => listener());
    await vi.waitFor(() => expect(useRailLayout.getState().hidden).toEqual(["steps"]));
  });
});
