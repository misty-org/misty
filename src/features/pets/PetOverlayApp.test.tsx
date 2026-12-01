import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => {
  const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();
  return {
    listeners,
    emit(name: string, payload: unknown) {
      for (const listener of listeners.get(name) ?? []) listener({ payload });
    },
  };
});

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, listener: (event: { payload: unknown }) => void) => {
    const set = host.listeners.get(name) ?? new Set();
    set.add(listener);
    host.listeners.set(name, set);
    return () => set.delete(listener);
  }),
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    outerPosition: async () => ({ x: 200, y: 100 }),
    scaleFactor: async () => 2,
  }),
}));
vi.mock("./pets_api", async (original) => ({
  ...(await original<object>()),
  petsApi: {
    settings: vi.fn(),
    overlayState: vi.fn(),
    getPackage: vi.fn(),
    setScale: vi.fn(),
    savePosition: vi.fn(),
  },
}));

import { PetOverlayApp } from "./PetOverlayApp";
import { petsApi } from "./pets_api";

const api = vi.mocked(petsApi);
const cat = {
  id: "cat",
  displayName: "Cat",
  description: "A sleepy cat",
  spriteVersionNumber: 1,
  spritesheetPath: "/pets/cat.webp",
  spritesheetDataUrl: "data:image/webp;base64,AA",
  frameCounts: [],
};

const sprite = () => screen.getByRole("button", { name: "A sleepy cat" });
const pet = () => screen.getByRole("main", { name: "Cat" });
const offset = () =>
  sprite()
    .style.backgroundPosition.split(" ")
    .map((part) => parseFloat(part));

async function shown() {
  render(<PetOverlayApp />);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
}

function state(more: Record<string, unknown>) {
  act(() => host.emit("misty://pet-state", more));
}

beforeEach(() => {
  vi.useFakeTimers();
  host.listeners.clear();
  window.matchMedia = vi.fn(() => ({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  })) as never;
  api.settings
    .mockReset()
    .mockResolvedValue({ enabled: true, petId: " cat ", scale: 1, position: null });
  api.overlayState.mockReset().mockResolvedValue({ status: "idle", activity: "idle" } as never);
  api.getPackage.mockReset().mockResolvedValue(cat);
  api.setScale.mockReset().mockImplementation(async (scale) => scale);
  api.savePosition.mockReset().mockResolvedValue(undefined);
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("the pet on the desktop", () => {
  it("shows nothing until a pet is chosen", async () => {
    api.settings.mockResolvedValue({ enabled: true, petId: "  ", scale: 1, position: null });
    await shown();
    expect(screen.queryByRole("main")).toBeNull();
    expect(api.getPackage).not.toHaveBeenCalled();
  });

  it("shows nothing when the pet can't load", async () => {
    const logged = vi.spyOn(console, "error").mockImplementation(() => undefined);
    api.getPackage.mockRejectedValue(new Error("missing"));
    await shown();
    expect(screen.queryByRole("main")).toBeNull();
    expect(logged).toHaveBeenCalled();
  });

  it("loads the chosen pet and says what the agent is doing", async () => {
    await shown();
    expect(api.getPackage).toHaveBeenCalledWith("cat");
    expect(pet()).toBeTruthy();
    expect(screen.queryByLabelText("Scout: Running a command")).toBeNull();
    state({ status: "running", activity: "command", sessionName: " Scout " });
    expect(screen.getByLabelText("Scout: Running a command")).toBeTruthy();
    state({ status: "waiting", activity: "waiting", sessionName: null });
    expect(screen.getByLabelText("Needs you")).toBeTruthy();
    state({ status: "idle", activity: "completed", sessionName: "Quill" });
    expect(screen.getByLabelText("Quill: Done")).toBeTruthy();
  });

  it("animates through its frames and jumps when the pointer is over it", async () => {
    await shown();
    state({ status: "running", activity: "tool" });
    const first = sprite().style.backgroundPosition;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(180);
    });
    expect(sprite().style.backgroundPosition).not.toBe(first);
    state({ status: "idle", activity: "idle", cursorOver: true });
    expect(offset()[0]).toBeCloseTo(0);
    expect(offset()[1]).toBeCloseTo(-374.4);
    state({
      status: "idle",
      activity: "idle",
      cursorOver: false,
      cursorNearby: true,
      lookDirection: 2,
    });
    expect(offset()[0]).toBeCloseTo(-230.4);
    expect(offset()[1]).toBeCloseTo(-1123.2);
    state({ status: "idle", activity: "idle", cursorNearby: false });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(7000);
    });
    expect(pet()).toBeTruthy();
  });

  it("grows a size on a right click or Enter, and keeps its size when that fails", async () => {
    await shown();
    const width = () => pet().style.width;
    expect(width()).toBe("252px");
    fireEvent.contextMenu(sprite());
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(api.setScale).toHaveBeenCalledWith(1.25);
    expect(width()).toBe("315px");
    api.setScale.mockRejectedValue(new Error("no"));
    fireEvent.keyDown(sprite(), { key: "Enter" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(api.setScale).toHaveBeenLastCalledWith(1.5);
    expect(width()).toBe("315px");
    fireEvent.keyDown(sprite(), { key: "a" });
    expect(api.setScale).toHaveBeenCalledTimes(2);
    act(() => host.emit("misty://pet-scale", 0.5));
    expect(width()).toBe("126px");
  });

  it("remembers where it was dropped", async () => {
    await shown();
    fireEvent.mouseUp(sprite());
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    const [saved] = api.savePosition.mock.calls[0]!;
    expect(saved.x).toBeCloseTo(168.4);
    expect(saved.y).toBe(114);
    api.savePosition.mockRejectedValue(new Error("no"));
    fireEvent.mouseUp(sprite());
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(pet()).toBeTruthy();
  });
});
