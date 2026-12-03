import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  trail: [] as [number, number][] | Error,
  strokes: [] as [number, number][],
}));

vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async () => {
    if (host.trail instanceof Error) throw host.trail;
    return host.trail;
  }),
}));

import type { DisplayCapture } from "./protocol";
import { trailNote, withTrail } from "./companion_trail";

const capture = (patch: Partial<DisplayCapture> = {}) =>
  ({
    dataUrl: "data:image/png;base64,AAAA",
    mimeType: "image/png",
    width: 1000,
    height: 500,
    contentHash: "hash",
    display: { id: 1, x: 0, y: 0, width: 2000, height: 1000 },
    ...patch,
  }) as DisplayCapture;

beforeEach(() => {
  host.trail = [];
  host.strokes = [];
  Object.defineProperty(HTMLImageElement.prototype, "decode", {
    configurable: true,
    value: async () => undefined,
  });
  vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockImplementation(
    (type?: string) => `data:${type};marked`,
  );
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(
    () =>
      ({
        drawImage: () => undefined,
        beginPath: () => undefined,
        moveTo: (x: number, y: number) => host.strokes.push([x, y]),
        lineTo: (x: number, y: number) => host.strokes.push([x, y]),
        stroke: () => undefined,
      }) as never,
  );
});

describe("withTrail", () => {
  it("leaves the screens alone when the pointer barely moved", async () => {
    host.trail = [
      [0, 0],
      [10, 10],
    ];
    const screens = [capture()];
    expect(await withTrail(screens, 1)).toEqual({ screens, drawn: false });
  });

  it("leaves the screens alone when the trail can't be read", async () => {
    host.trail = new Error("no trail");
    const screens = [capture()];
    expect(await withTrail(screens, 1)).toEqual({ screens, drawn: false });
  });

  it("draws the pointer's trail on the screen it crossed, scaled to the picture", async () => {
    host.trail = [
      [100, 100],
      [400, 100],
      [400, 300],
    ];
    const other = capture({
      display: { id: 2, x: 5000, y: 0, width: 2000, height: 1000 } as never,
    });
    const result = await withTrail([capture(), other], 3);
    expect(result.drawn).toBe(true);
    expect(result.screens[0]).toMatchObject({
      dataUrl: "data:image/png;marked",
      mimeType: "image/png",
      contentHash: "hash:trail",
      trail: true,
    });
    expect(result.screens[1]).toBe(other);
    expect(host.strokes).toEqual([
      [50, 50],
      [200, 50],
      [200, 150],
    ]);
  });

  it("marks a JPEG picture as a JPEG", async () => {
    host.trail = [
      [0, 0],
      [300, 0],
    ];
    const result = await withTrail([capture({ mimeType: "image/jpeg" as never })], 1);
    expect(result.screens[0]).toMatchObject({
      mimeType: "image/jpeg",
      dataUrl: "data:image/jpeg;marked",
    });
  });

  it("skips a picture with no size", async () => {
    host.trail = [
      [0, 0],
      [300, 0],
    ];
    const empty = capture({ width: 0 });
    expect(await withTrail([empty], 1)).toEqual({ screens: [empty], drawn: false });
  });

  it("tells the engine what the drawn line means", () => {
    expect(trailNote).toMatch(/red line/);
  });
});
