import { beforeEach, describe, expect, it, vi } from "vitest";

const device = vi.hoisted(() => ({
  stored: { seen: [] as string[] } as { seen?: string[] } | undefined,
  read: vi.fn(),
  update: vi.fn(),
}));

vi.mock("@/features/agents", () => ({
  readDeviceState: device.read,
  updateDeviceState: device.update,
}));

import { tourForRoute } from "./TourHost";
import { startTour, startTourEvent, useTours } from "./tour_store";

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("which tours the person has seen", () => {
  beforeEach(() => {
    device.stored = { seen: [] };
    device.read.mockReset();
    device.read.mockImplementation(async () => device.stored);
    device.update.mockReset();
    device.update.mockImplementation(
      async (_scope: string, _empty: unknown, change: (state: { seen: string[] }) => unknown) => {
        device.stored = change({ seen: device.stored?.seen ?? [] }) as { seen: string[] };
      },
    );
    useTours.setState({ seen: [], loaded: false, active: null });
  });

  it("reads the tours seen on this device", async () => {
    device.stored = { seen: ["welcome"] };
    await useTours.getState().load();
    expect(useTours.getState()).toMatchObject({ seen: ["welcome"], loaded: true });
    device.stored = undefined;
    await useTours.getState().load();
    expect(useTours.getState().seen).toEqual([]);
  });

  it("forgets nothing when the device can't be read, but isn't ready either", async () => {
    device.read.mockRejectedValueOnce(new Error("no db"));
    await useTours.getState().load();
    expect(useTours.getState()).toMatchObject({ seen: [], loaded: false });
  });

  it("opens one tour at a time and remembers it once closed", async () => {
    useTours.getState().open("welcome");
    useTours.getState().open("space");
    expect(useTours.getState().active).toBe("welcome");
    useTours.getState().close();
    expect(useTours.getState()).toMatchObject({ active: null, seen: ["welcome"] });
    await flush();
    expect(device.stored).toEqual({ seen: ["welcome"] });
    expect(useTours.getState().loaded).toBe(true);
  });

  it("doesn't save a tour it already remembers", () => {
    useTours.setState({ seen: ["space"] });
    useTours.getState().open("space");
    useTours.getState().close();
    useTours.getState().close();
    expect(device.update).not.toHaveBeenCalled();
  });

  it("keeps what it just saved when a read lands mid-save", async () => {
    device.read.mockImplementationOnce(async () => ({ seen: [] }));
    const loading = useTours.getState().load();
    useTours.getState().open("search");
    useTours.getState().close();
    await loading;
    expect(useTours.getState().seen).toEqual(["search"]);
  });

  it("asks for a tour of the page in view by default", () => {
    const heard = vi.fn();
    window.addEventListener(startTourEvent, heard);
    startTour();
    startTour("space");
    window.removeEventListener(startTourEvent, heard);
    expect(heard.mock.calls.map(([event]) => (event as CustomEvent).detail)).toEqual([
      "here",
      "space",
    ]);
  });

  it("names a route's tour from its path alone", () => {
    expect(tourForRoute("/spaces/s1/chat?thread=t")).toBe("space-chat");
    expect(tourForRoute("/agents#top")).toBe("welcome");
    expect(tourForRoute("/files")).toBeNull();
  });
});
