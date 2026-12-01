// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { describe, expect, it, vi } from "vitest";
import { scrollRangeIntoView } from "./dom_text_search";

describe("scrollRangeIntoView", () => {
  function box(top: number, bottom: number): DOMRect {
    return {
      top,
      bottom,
      left: 0,
      right: 100,
      width: 100,
      height: bottom - top,
      x: 0,
      y: top,
      toJSON: () => ({}),
    } as DOMRect;
  }

  function fakeRange(rect: DOMRect): Range {
    const range = document.createRange();
    range.getBoundingClientRect = () => rect;
    return range;
  }

  it("scrolls a match below the view just into view with margin", () => {
    const scrollEl = document.createElement("div");
    scrollEl.getBoundingClientRect = () => box(100, 300);
    scrollRangeIntoView(scrollEl, fakeRange(box(400, 420)));
    expect(scrollEl.scrollTop).toBe(144);
  });

  it("scrolls a match above the view back with margin", () => {
    const scrollEl = document.createElement("div");
    scrollEl.getBoundingClientRect = () => box(100, 300);
    scrollEl.scrollTop = 200;
    scrollRangeIntoView(scrollEl, fakeRange(box(90, 110)));
    expect(scrollEl.scrollTop).toBe(166);
  });

  it("leaves an already-visible match alone", () => {
    const scrollEl = document.createElement("div");
    scrollEl.getBoundingClientRect = () => box(100, 300);
    scrollEl.scrollTop = 50;
    scrollRangeIntoView(scrollEl, fakeRange(box(150, 170)));
    expect(scrollEl.scrollTop).toBe(50);
  });

  it("keeps a match clear of the container's scroll padding when asked", () => {
    const style = vi
      .spyOn(globalThis, "getComputedStyle")
      .mockReturnValue({ scrollPaddingTop: "40px" } as CSSStyleDeclaration);
    const scrollEl = document.createElement("div");
    scrollEl.getBoundingClientRect = () => box(100, 300);
    scrollEl.scrollTop = 50;
    scrollRangeIntoView(scrollEl, fakeRange(box(150, 170)));
    expect(scrollEl.scrollTop).toBe(50);
    scrollRangeIntoView(scrollEl, fakeRange(box(150, 170)), { scrollPadding: true });
    expect(scrollEl.scrollTop).toBe(36);
    style.mockRestore();
  });

  it("is inert without a container or range", () => {
    const scrollEl = document.createElement("div");
    scrollEl.getBoundingClientRect = () => box(100, 300);
    expect(() => scrollRangeIntoView(null, fakeRange(box(400, 420)))).not.toThrow();
    expect(() => scrollRangeIntoView(scrollEl, undefined)).not.toThrow();
  });
});
