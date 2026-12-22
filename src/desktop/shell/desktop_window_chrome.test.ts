import { describe, expect, it } from "vitest";

import { shouldSuppressWindowDrag } from "@/desktop/shell/DesktopLayout/use_desktop_window_chrome";
import {
  desktopTitlebarNavigationGeometry,
  desktopTitlebarNavigationInset,
  windowsTitlebarControlsFallbackWidth,
} from "@/desktop/shell/DesktopLayout/styles";

describe("desktop window chrome drag suppression", () => {
  it("lets plain titlebar surfaces start a native window drag", () => {
    const titlebar = document.createElement("div");

    expect(shouldSuppressWindowDrag(titlebar)).toBe(false);
  });

  it("suppresses native window drag for controls and nested controls", () => {
    const shell = document.createElement("div");
    shell.innerHTML = '<span><button type="button">Action</button></span>';

    expect(shouldSuppressWindowDrag(shell.querySelector("button"))).toBe(true);
  });

  it("suppresses native window drag for HTML reorder sources", () => {
    const tab = document.createElement("div");
    tab.draggable = true;

    expect(shouldSuppressWindowDrag(tab)).toBe(true);
  });

  it("suppresses native window drag inside marked pointer drag sources", () => {
    const card = document.createElement("article");
    card.dataset.mistyWindowDragBlock = "true";
    const title = document.createElement("span");
    card.append(title);

    expect(shouldSuppressWindowDrag(title)).toBe(true);
  });

  it("suppresses native window drag from TipTap block controls", () => {
    const editor = document.createElement("div");
    editor.dataset.mistyWindowDragBlock = "true";
    const handle = document.createElement("button");
    editor.append(handle);

    expect(shouldSuppressWindowDrag(handle)).toBe(true);
    expect(shouldSuppressWindowDrag(editor)).toBe(true);
  });
});

describe("desktop titlebar zoom geometry", () => {
  it.each([0.8, 1, 1.4, 2])(
    "keeps the titlebar controls fixed in window pixels at %sx zoom",
    (zoom) => {
      const geometry = desktopTitlebarNavigationGeometry(zoom);

      expect(geometry.left * zoom).toBeCloseTo(desktopTitlebarNavigationInset);
      expect(geometry.scale * zoom).toBeCloseTo(1);
    },
  );

  it("falls back safely when the zoom is invalid", () => {
    expect(desktopTitlebarNavigationGeometry(Number.NaN)).toEqual({
      left: desktopTitlebarNavigationInset,
      scale: 1,
    });
  });

  it.each([0.8, 1, 1.4, 2])(
    "keeps the Windows left controls at a native-pixel inset at %sx zoom",
    (zoom) => {
      const geometry = desktopTitlebarNavigationGeometry(
        zoom,
        windowsTitlebarControlsFallbackWidth,
      );

      expect(geometry.left * zoom).toBeCloseTo(windowsTitlebarControlsFallbackWidth);
      expect(geometry.scale * zoom).toBeCloseTo(1);
    },
  );
});
