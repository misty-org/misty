import { afterEach, expect, it, vi } from "vitest";
import { attachTerminalViewer } from "./terminal_viewer";
import { receiveTerminalOutput } from "./sessions";
import { terminalGraphics } from "./terminal_graphics";

vi.mock("./terminal_api", () => ({ terminalAPI: { detach: vi.fn(async () => {}) } }));
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const alternate = "\x1b[?1049h";
const apc = (body: string) => "\x1b_G" + body + "\x1b\\";
function header(width: number, height: number) {
  // Synthetic static PNG envelope for a stub decoder. Browser tests use
  // real PNG data and verify the decoded pixel instead.
  const data = new Uint8Array(57);
  const view = new DataView(data.buffer);
  for (const [offset, value] of [
    [0, 0x89504e47],
    [4, 0x0d0a1a0a],
    [8, 13],
    [12, 0x49484452],
    [16, width],
    [20, height],
    [37, 0x49444154],
    [49, 0x49454e44],
  ])
    view.setUint32(offset, value);
  return btoa(String.fromCharCode(...data));
}
function image(id = 1, width = 1, height = 1, png = header(width, height)) {
  return apc(`a=t,t=d,f=100,s=${width},v=${height},i=${id},q=2,m=0;${png}`);
}
function fakeScreen() {
  const element = document.createElement("div");
  const grid = document.createElement("div");
  grid.className = "xterm-screen";
  element.appendChild(grid);
  return { element, cols: 80, rows: 24, resize: vi.fn(), write: vi.fn(), reset: vi.fn() };
}

it("never decodes before authorization and drops incomplete or late data on session and Space change", async () => {
  const bitmap = { width: 1, height: 1, close: vi.fn() };
  let complete!: (value: typeof bitmap) => void;
  const decode = vi.fn(() => new Promise<typeof bitmap>((resolve) => (complete = resolve)));
  vi.stubGlobal("createImageBitmap", decode);
  const id = "tui-" + crypto.randomUUID();
  const emit = (data: string, reset = false) => receiveTerminalOutput([{ id, data, reset }]);
  const view = () => ({ screen: fakeScreen(), visible: () => true, control: vi.fn() });
  const denied = attachTerminalViewer(
    "space-a",
    id,
    async () => {
      emit(alternate + image(), true);
      throw Error("denied");
    },
    view(),
  );
  await expect(denied.ready).rejects.toThrow("denied");
  await denied.release();
  expect(decode).not.toHaveBeenCalled();

  const first = attachTerminalViewer(
    "space-a",
    id,
    async () => {
      emit(alternate + image(), true);
      expect(decode).not.toHaveBeenCalled();
    },
    view(),
  );
  await first.ready;
  expect(decode).toHaveBeenCalledOnce();
  emit(image().slice(0, -10));
  await first.release();
  const second = attachTerminalViewer("space-b", id, async () => {}, view());
  await second.ready;
  emit(alternate + image().slice(-10), true);
  complete(bitmap);
  await Promise.resolve();
  expect(bitmap.close).toHaveBeenCalledOnce();
  expect(decode).toHaveBeenCalledOnce();
  await second.release();
});

it("checks the embedded PNG dimensions, rejects non-PNG data and limits concurrent decodes", async () => {
  const jobs: ((bitmap: { width: number; height: number; close: () => void }) => void)[] = [];
  const decode = vi.fn(() => new Promise((resolve) => jobs.push(resolve)));
  vi.stubGlobal("createImageBitmap", decode);
  const display = terminalGraphics(fakeScreen())!;
  display.filter(
    alternate + image(1, 1, 1, header(4096, 4096)) + image(2, 1, 1, btoa("not an image")),
  );
  expect(decode).not.toHaveBeenCalled();
  display.filter(image(1) + image(2) + image(3));
  expect(decode).toHaveBeenCalledTimes(2);
  display.clear();
  const close = vi.fn();
  for (const finish of jobs) finish({ width: 1, height: 1, close });
  await Promise.resolve();
  expect(close).toHaveBeenCalledTimes(2);
  display.dispose();
});

it("bounds aggregate decoded pixels and closes all evicted textures", async () => {
  const close = vi.fn();
  const decode = vi.fn(async () => ({ width: 2048, height: 1024, close }));
  vi.stubGlobal("createImageBitmap", decode);
  const display = terminalGraphics(fakeScreen())!;
  display.filter(alternate);
  for (const id of [1, 2, 3]) {
    display.filter(image(id, 2048, 1024));
    await Promise.resolve();
  }
  expect(decode).toHaveBeenCalledTimes(3);
  expect(close).toHaveBeenCalledOnce();
  display.dispose();
  expect(close).toHaveBeenCalledTimes(3);
});
