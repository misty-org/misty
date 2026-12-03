import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  rendered: [] as unknown[][],
  views: [] as {
    updates: unknown[][];
    disposed: number;
    onPick: (part: { id: string; label?: string }) => void;
  }[],
  asked: [] as unknown[],
  empty: false,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (_command: string, args: unknown) => {
    host.asked.push(args);
  }),
}));
vi.mock("./model_view", () => ({
  createModelView: vi.fn(
    async (_stage: HTMLElement, options: { onPick: (part: unknown) => void }) => {
      const view = { updates: [] as unknown[][], disposed: 0, onPick: options.onPick };
      host.views.push(view);
      return {
        update: (...args: unknown[]) => view.updates.push(args),
        dispose: () => {
          view.disposed++;
        },
      };
    },
  ),
}));
vi.mock("./sketch_render", () => ({
  SKETCH_PADDING: 16,
  renderSketch: vi.fn(async (elements: unknown[]) => {
    host.rendered.push(elements);
    if (host.empty) return undefined;
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    return { svg, bounds: { x: 100, y: 50 } };
  }),
}));

import { createSketchPainter } from "./overlay_sketch";

const display = { id: 1, x: 0, y: 0, width: 2000, height: 1000 };
const sketch = (patch: Record<string, unknown> = {}) =>
  ({
    id: "s1",
    surface: "board",
    title: "Gears",
    displayId: 1,
    done: false,
    elements: [{ id: "a", type: "rectangle", x: 0, y: 0, width: 10, height: 10 }],
    ...patch,
  }) as never;

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

beforeEach(() => {
  host.rendered = [];
  host.views = [];
  host.asked = [];
  host.empty = false;
});

describe("createSketchPainter", () => {
  it("draws a board on a card near the pointer and redraws only when the sketch changes", async () => {
    const layer = document.createElement("div");
    const paint = createSketchPainter(layer);
    paint(sketch(), display, 2, { x: 100, y: 100 });
    await settle();
    const card = layer.firstElementChild as HTMLDivElement;
    expect(card.textContent).toBe("Gears");
    expect(card.querySelector("svg")?.getAttribute("preserveAspectRatio")).toBe("xMidYMid meet");
    paint(sketch(), display, 2, { x: 100, y: 100 });
    expect(host.rendered).toHaveLength(1);
    paint(sketch({ done: true }), display, 2, { x: 100, y: 100 });
    await settle();
    expect(layer.firstElementChild).toBe(card);
    expect(card.querySelectorAll("svg")).toHaveLength(1);
    expect(paint.modelCard()).toBeUndefined();
  });

  it("clears the layer when the sketch goes or belongs to another display", async () => {
    const layer = document.createElement("div");
    const paint = createSketchPainter(layer);
    paint(sketch({ displayId: 2 }), display, 1, { x: 5, y: 5 });
    expect(layer.childElementCount).toBe(0);
    paint(sketch({ displayId: undefined }), display, 1, { x: 5, y: 5 });
    await settle();
    expect(layer.childElementCount).toBe(1);
    paint(undefined, display, 1, { x: 5, y: 5 });
    expect(layer.childElementCount).toBe(0);
    paint(sketch({ displayId: undefined }), display, 1, { x: -1, y: 5 });
    expect(layer.childElementCount).toBe(0);
  });

  it("shows a model the person can turn, and asks about a part they pick", async () => {
    const layer = document.createElement("div");
    const paint = createSketchPainter(layer);
    const parts = [
      { id: "wheel", label: "Wheel", say: true },
      { id: "axle", say: true },
      { id: "frame" },
    ];
    paint(sketch({ surface: "model", elements: parts }), display, 1, { x: -1, y: -1 });
    await settle();
    expect(host.views).toHaveLength(1);
    expect(host.views[0]!.updates[0]).toEqual([parts, "axle"]);
    expect(paint.modelCard()).toBeDefined();
    host.views[0]!.onPick({ id: "wheel", label: "Wheel" });
    host.views[0]!.onPick({ id: "axle" });
    expect(host.asked).toEqual([{ part: "Wheel" }, { part: "axle" }]);
    paint(sketch({ id: "s2", surface: "model", elements: parts }), display, 1, { x: -1, y: -1 });
    await settle();
    expect(host.views[0]!.disposed).toBe(1);
    paint(undefined, display, 1, { x: 0, y: 0 });
    await settle();
    expect(host.views[1]!.disposed).toBe(1);
  });

  it("draws marks on the screen where they belong on this display", async () => {
    const layer = document.createElement("div");
    const paint = createSketchPainter(layer);
    paint(sketch({ surface: "screen" }), { ...display, x: 200, y: 100 }, 2, { x: 0, y: 0 });
    await settle();
    const svg = layer.querySelector("svg") as SVGElement;
    expect(svg.style.transform).toBe("translate(84px, 34px)");
    host.empty = true;
    paint(sketch({ surface: "screen", done: true }), display, 2, { x: 0, y: 0 });
    await settle();
    expect(layer.childElementCount).toBe(0);
  });
});
