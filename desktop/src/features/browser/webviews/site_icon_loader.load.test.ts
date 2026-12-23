import { beforeEach, expect, it, vi } from "vitest";
import type * as SiteIconLoaderModule from "./site_icon_loader";

const invoke = vi.hoisted(() => vi.fn());
const tauri = vi.hoisted(() => ({ present: true }));
vi.mock("@/native/invoke", () => ({ invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => tauri.present }));

let loader: typeof SiteIconLoaderModule;
let images: { src: string; fail: boolean }[];

class FakeImage {
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  naturalWidth = 32;
  naturalHeight = 16;
  set src(value: string) {
    const fail = value.includes("broken");
    images.push({ src: value, fail });
    queueMicrotask(() => (fail ? this.onerror?.() : this.onload?.()));
  }
}

beforeEach(async () => {
  images = [];
  tauri.present = true;
  invoke.mockReset();
  vi.stubGlobal("Image", FakeImage);
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
    drawImage: vi.fn(),
    getImageData: (_x: number, _y: number, width: number, height: number) => ({
      data: new Uint8ClampedArray(width * height * 4).fill(255),
    }),
  } as unknown as CanvasRenderingContext2D);
  vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockReturnValue("data:image/png;base64,ICON");
  vi.resetModules();
  loader = await import("./site_icon_loader");
});

it("uses an icon address as it is outside Misty's window or off the web", async () => {
  tauri.present = false;
  expect(loader.knownSiteIcon("https://a.com/favicon.ico")).toEqual({
    src: "https://a.com/favicon.ico",
    tone: "mixed",
  });
  tauri.present = true;
  await expect(loader.loadSiteIcon("data:image/png;base64,X")).resolves.toEqual({
    src: "data:image/png;base64,X",
    tone: "mixed",
  });
  expect(invoke).not.toHaveBeenCalled();
});

it("fetches a web icon once, shrinks it and reads its tone", async () => {
  invoke.mockResolvedValue("data:image/x-icon;base64,RAW");
  const url = "https://a.com/favicon.ico";
  expect(loader.knownSiteIcon(url)).toBeUndefined();
  const [first, second] = await Promise.all([loader.loadSiteIcon(url), loader.loadSiteIcon(url)]);
  expect(first).toEqual({ src: "data:image/png;base64,ICON", tone: "light" });
  expect(second).toBe(first);
  expect(invoke).toHaveBeenCalledTimes(1);
  expect(invoke).toHaveBeenCalledWith("browser_site_icon", { url });
  expect(loader.knownSiteIcon(url)).toEqual(first);
  await loader.loadSiteIcon(url);
  expect(invoke).toHaveBeenCalledTimes(1);
});

it("keeps the icon as it came when it can't be drawn", async () => {
  vi.mocked(HTMLCanvasElement.prototype.getContext).mockReturnValue(null);
  invoke.mockResolvedValue("data:image/x-icon;base64,RAW");
  await expect(loader.loadSiteIcon("https://b.com/i.ico")).resolves.toEqual({
    src: "data:image/x-icon;base64,RAW",
    tone: "mixed",
  });
});

it("remembers a missing icon for a while, then tries again", async () => {
  invoke.mockRejectedValue(new Error("not found"));
  const url = "https://c.com/favicon.ico";
  await expect(loader.loadSiteIcon(url)).resolves.toBeNull();
  expect(loader.knownSiteIcon(url)).toBeNull();
  const now = Date.now();
  vi.spyOn(Date, "now").mockReturnValue(now + 6 * 60 * 1000);
  expect(loader.knownSiteIcon(url)).toBeUndefined();
});

it("gives up on an icon that won't decode", async () => {
  invoke.mockResolvedValue("data:broken");
  await expect(loader.loadSiteIcon("https://d.com/x.ico")).resolves.toBeNull();
});

it("asks a site on a private address for its own favicon", async () => {
  invoke.mockRejectedValue("blocked: private_address");
  await expect(loader.loadSiteIcon("http://192.168.1.2/")).resolves.toEqual({
    src: "http://192.168.1.2/favicon.ico",
    tone: "mixed",
  });
  await expect(loader.loadSiteIcon("http://192.168.1.2/icon.png?x=1")).resolves.toEqual({
    src: "http://192.168.1.2/icon.png?x=1",
    tone: "mixed",
  });
});

it("falls back from the reported icon to the site's own", async () => {
  invoke.mockImplementation(async (_command: string, { url }: { url: string }) => {
    if (url.includes("reported")) throw new Error("gone");
    return "data:image/x-icon;base64,SITE";
  });
  const icon = await loader.loadPageIcon(
    "https://e.com/some/page?q=1",
    "https://e.com/reported.ico",
  );
  expect(icon).toEqual({ src: "data:image/png;base64,ICON", tone: "light" });
  expect(invoke).toHaveBeenLastCalledWith("browser_site_icon", { url: "https://e.com/" });
  expect(loader.knownPageIcon("https://e.com/other", "https://e.com/reported.ico")).toEqual(icon);
  expect(loader.knownPageIcon("about:blank")).toEqual({ src: "about:blank", tone: "mixed" });
  await expect(loader.loadPageIcon("https://e.com/", "https://e.com/ok.ico")).resolves.toEqual(
    icon,
  );
});

it("keeps at most 256 icons", async () => {
  invoke.mockRejectedValue(new Error("none"));
  for (let index = 0; index < 257; index += 1)
    await loader.loadSiteIcon(`https://site${index}.com/favicon.ico`);
  expect(loader.knownSiteIcon("https://site0.com/favicon.ico")).toBeUndefined();
  expect(loader.knownSiteIcon("https://site256.com/favicon.ico")).toBeNull();
});
