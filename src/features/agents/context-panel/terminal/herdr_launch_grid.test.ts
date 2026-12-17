import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { apiMocks, resizeMocks, xtermMocks } from "./terminal_view.fixture";
import { initialHerdrGrid } from "./herdr_launch_grid";

const stage = document.createElement("div");
function size(width: number, height: number) {
  stage.getClientRects = () => [new DOMRect(0, 0, width, height)] as unknown as DOMRectList;
}
const refit = () => resizeMocks.callbacks.at(-1)!([], {} as ResizeObserver);

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame"] });
  vi.stubGlobal("ResizeObserver", resizeMocks.FakeResizeObserver);
  xtermMocks.instances.length = xtermMocks.fits.length = resizeMocks.callbacks.length = 0;
  stage.removeAttribute("inert");
  size(640, 384);
  document.body.appendChild(stage);
});

afterEach(() => {
  stage.remove();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it("waits through a cold zero-width mount and an inert mode transition", async () => {
  size(0, 384);
  const pending = initialHerdrGrid(stage);
  await vi.advanceTimersByTimeAsync(350);
  expect(xtermMocks.instances).toHaveLength(0);
  stage.setAttribute("inert", "");
  size(640, 384);
  refit();
  await vi.advanceTimersByTimeAsync(100);
  expect(xtermMocks.instances).toHaveLength(0);
  stage.removeAttribute("inert");
  await vi.advanceTimersByTimeAsync(100);
  expect(await pending).toEqual({ cols: 80, rows: 24 });
  expect(stage.childElementCount).toBe(0);
});

function minimumCells() {
  vi.spyOn(xtermMocks.FakeTerminal.prototype, "open").mockImplementation(() => {
    xtermMocks.fits.at(-1)!.proposeDimensions.mockReturnValue({ cols: 2, rows: 1 });
  });
}

it("discards the placeholder cell count and measures the expanded pane before starting", async () => {
  minimumCells();
  const pending = initialHerdrGrid(stage);
  await vi.advanceTimersByTimeAsync(500);
  const term = xtermMocks.instances[0]!;
  expect(term.disposed).toBe(false);
  xtermMocks.fits[0]!.proposeDimensions.mockReturnValue({ cols: 141, rows: 52 });
  refit();
  expect(await pending).toEqual({ cols: 141, rows: 52 });
  expect(term.disposed).toBe(true);
  expect(stage.childElementCount).toBe(0);
});

it("releases an unusable probe without launching a guessed grid", async () => {
  minimumCells();
  const stopped = expect(initialHerdrGrid(stage)).rejects.toThrow(/enlarge/);
  await vi.advanceTimersByTimeAsync(2400);
  await stopped;
  expect(xtermMocks.instances[0]!.disposed).toBe(true);
  expect(stage.childElementCount).toBe(0);
  expect(apiMocks.open).not.toHaveBeenCalled();
});

it("cannot measure an absent or removed destination", async () => {
  await expect(initialHerdrGrid(null)).rejects.toThrow(/enlarge/);
  size(640, 0);
  const pending = initialHerdrGrid(stage);
  stage.remove();
  refit();
  await expect(pending).rejects.toThrow(/enlarge/);
  expect(xtermMocks.instances).toHaveLength(0);
});
