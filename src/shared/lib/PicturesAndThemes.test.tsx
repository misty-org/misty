import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type * as UiModule from "@misty/ui";

type UiStorage = Parameters<typeof UiModule.setUiStorage>[0];

const ui = vi.hoisted(() => ({ storage: undefined as undefined | UiStorage }));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof UiModule>()),
  setUiStorage: (storage: UiStorage) => {
    ui.storage = storage;
  },
}));

import { profileBannerSize } from "@misty/ui";
import { bannerRatio, fullBannerCrop, toBannerPng } from "./banner_png";
import {
  editorFontExtension,
  editorFonts,
  editorPageThemeExtension,
  editorThemeExtension,
  editorThemes,
} from "./codemirror/editor_themes";
import { mistyEditorTheme } from "./codemirror/misty_theme";
import {
  decodedPictureUrl,
  showPicturePreview,
  usePicturePreview,
  usePicturePreviews,
} from "./picture_previews";
import {
  computedMonoFontStack,
  DEFAULT_MONO_STACK,
  terminalFontFamily,
  terminalTheme,
} from "./terminal/appearance";
import { installUiStorage } from "./ui_storage";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  document.documentElement.classList.remove("dark");
  document.documentElement.removeAttribute("style");
});

describe("a profile banner", () => {
  it("crops a picture to the banner's shape around its middle", () => {
    const wide = fullBannerCrop(bannerRatio * 200, 100);
    expect(wide.width).toBeCloseTo(0.5);
    expect(wide.x).toBeCloseTo(0.25);
    expect(wide.height).toBe(1);
    const tall = fullBannerCrop(bannerRatio * 100, 200);
    expect(tall.width).toBe(1);
    expect(tall.height).toBeCloseTo(0.5);
    expect(tall.y).toBeCloseTo(0.25);
  });

  it("draws the crop at the banner's size, no larger than the picture gives", async () => {
    const drawImage = vi.fn();
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
      drawImage,
    } as unknown as CanvasRenderingContext2D);
    const png = new Blob(["png"], { type: "image/png" });
    vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation(function (
      this: HTMLCanvasElement,
      done: BlobCallback,
    ) {
      expect(this.width).toBe(profileBannerSize.width);
      done(png);
    });
    const image = { width: profileBannerSize.width * 4, height: 4000 } as ImageBitmap;
    await expect(toBannerPng(image, { x: 0, y: 0, width: 1, height: 1 })).resolves.toBe(png);
    expect(drawImage).toHaveBeenCalled();
  });

  it("says a picture couldn't be read when drawing it fails", async () => {
    const image = { width: 100, height: 50 } as ImageBitmap;
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    await expect(toBannerPng(image, fullBannerCrop(100, 50))).rejects.toThrow(
      "That image couldn't be read.",
    );
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
      drawImage: vi.fn(),
    } as unknown as CanvasRenderingContext2D);
    vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation((done) => done(null));
    await expect(toBannerPng(image, fullBannerCrop(100, 50))).rejects.toThrow(
      "That image couldn't be read.",
    );
  });
});

describe("a picture shown before it is saved", () => {
  it("shows the preview under its key until it is cleared", () => {
    const one = renderHook(() => usePicturePreview("me"));
    const all = renderHook(() => usePicturePreviews());
    expect(one.result.current).toBeNull();
    act(() => showPicturePreview("me", "blob:1"));
    expect(one.result.current).toBe("blob:1");
    expect(all.result.current.get("me")).toBe("blob:1");
    act(() => showPicturePreview("me", null));
    expect(one.result.current).toBeNull();
  });

  it("decodes the picture before handing back its address", async () => {
    URL.createObjectURL = vi.fn(() => "blob:2");
    const decode = vi.fn(() => Promise.reject(new Error("bad")));
    await expect(decodedPictureUrl(new Blob(["x"]))).resolves.toBe("blob:2");
    Object.defineProperty(HTMLImageElement.prototype, "decode", {
      configurable: true,
      value: decode,
    });
    try {
      await expect(decodedPictureUrl(new Blob(["x"]))).resolves.toBe("blob:2");
      expect(decode).toHaveBeenCalled();
    } finally {
      delete (HTMLImageElement.prototype as { decode?: unknown }).decode;
    }
  });
});

describe("the terminal's look", () => {
  it("uses the theme's mono font, else a system stack", () => {
    expect(terminalFontFamily()).toBe(DEFAULT_MONO_STACK);
    document.documentElement.style.setProperty("--font-mono", "Berkeley Mono");
    expect(computedMonoFontStack()).toBe("Berkeley Mono");
    expect(terminalFontFamily()).toBe("Berkeley Mono");
  });

  it("takes the page's colors when they are colors, with the dark or light palette", () => {
    const light = terminalTheme();
    expect(light).toMatchObject({ background: "#ffffff", foreground: "#1f2328" });
    document.documentElement.classList.add("dark");
    document.documentElement.style.setProperty("--misty-theme-card", "#222");
    document.documentElement.style.setProperty("--misty-theme-sidebar", "rgb(1, 2, 3)");
    document.documentElement.style.setProperty("--misty-theme-text", "var(--x)");
    expect(terminalTheme()).toMatchObject({ background: "#222", foreground: "#e0e0e0" });
    expect(terminalTheme("panel").background).toBe("rgb(1, 2, 3)");
    expect(terminalTheme("panel").brightWhite).toBe("#ffffff");
  });
});

describe("the editor's themes and fonts", () => {
  it("lists Misty's own theme first and builds each theme once", () => {
    expect(editorThemes[0]).toEqual({ value: "misty", label: "Misty" });
    expect(editorThemes.map((theme) => theme.value)).toContain("tokyo-night");
    const tokyo = editorThemeExtension("tokyo-night");
    expect(editorThemeExtension("tokyo-night")).toBe(tokyo);
    expect(editorThemeExtension("misty")).toBe(mistyEditorTheme);
  });

  it("gives a page Misty's gutters unless a named palette is picked", () => {
    expect(editorPageThemeExtension("one-dark")).toBe(editorThemeExtension("one-dark"));
    const page = editorPageThemeExtension("misty") as unknown[];
    expect(page[0]).toBe(mistyEditorTheme);
    expect(page).toHaveLength(2);
  });

  it("falls back to the first font for one it doesn't know", () => {
    expect(editorFonts[0]!.value).toBe("jetbrains-mono");
    const system = editorFontExtension("system");
    expect(editorFontExtension("system")).toBe(system);
    expect(editorFontExtension("comic")).not.toBe(system);
  });
});

describe("where shared components keep what people choose", () => {
  it("reads, writes and follows each scope as a device setting", () => {
    installUiStorage();
    const storage = ui.storage!;
    const scope = `ui-test-${Math.random()}`;
    expect(storage.read!(scope)).toBeUndefined();
    const heard = vi.fn();
    const stop = storage.subscribe!(scope, heard);
    storage.write!(scope, { view: "grid" });
    expect(storage.read!(scope)).toEqual({ view: "grid" });
    expect(heard).toHaveBeenCalled();
    stop();
  });
});
