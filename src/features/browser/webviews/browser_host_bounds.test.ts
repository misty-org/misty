import { afterEach, beforeEach, expect, it, vi } from "vitest";

const zoom = vi.hoisted(() => ({ scale: 1 }));
vi.mock("@/shared/hooks/use_app_zoom", () => ({ getAppliedAppRenderScale: () => zoom.scale }));

import { visibleBrowserBounds } from "./browser_host_bounds";

type Box = { left: number; top: number; right: number; bottom: number };
const styles = new Map<Element, Record<string, string>>();
const pseudo = new Map<Element, Record<string, string>>();

function place(element: HTMLElement, box: Box) {
  element.getBoundingClientRect = () =>
    ({
      ...box,
      x: box.left,
      y: box.top,
      width: box.right - box.left,
      height: box.bottom - box.top,
    }) as DOMRect;
}

function styled(values: Record<string, string>) {
  return {
    paddingTop: "",
    paddingRight: "",
    paddingBottom: "",
    paddingLeft: "",
    borderTopWidth: "",
    borderRightWidth: "",
    borderBottomWidth: "",
    borderLeftWidth: "",
    boxShadow: "",
    backgroundImage: "",
    ...values,
    getPropertyValue: (name: string) => values[name] ?? "",
  } as unknown as CSSStyleDeclaration;
}

beforeEach(() => {
  zoom.scale = 1;
  Object.defineProperty(window, "innerWidth", { configurable: true, value: 1000 });
  Object.defineProperty(window, "innerHeight", { configurable: true, value: 800 });
  vi.spyOn(window, "getComputedStyle").mockImplementation((element, kind) =>
    styled((kind ? pseudo : styles).get(element) ?? {}),
  );
});

afterEach(() => {
  document.body.innerHTML = "";
  styles.clear();
  pseudo.clear();
});

function host(box: Box) {
  const element = document.createElement("div");
  document.body.append(element);
  place(element, box);
  return element;
}

it("places the page over the visible part of its host", () => {
  expect(visibleBrowserBounds(host({ left: -10, top: 40.2, right: 1200, bottom: 600 }))).toEqual({
    x: 0,
    y: 40,
    width: 1000,
    height: 560,
  });
});

it("scales the place by the app's zoom", () => {
  zoom.scale = 1.5;
  expect(visibleBrowserBounds(host({ left: 10, top: 20, right: 110, bottom: 220 }))).toEqual({
    x: 15,
    y: 30,
    width: 150,
    height: 300,
  });
});

it("has no place for a host that is gone or too small", () => {
  const detached = document.createElement("div");
  expect(visibleBrowserBounds(detached)).toBeNull();
  expect(visibleBrowserBounds(host({ left: 10, top: 10, right: 11, bottom: 300 }))).toBeNull();
});

it("keeps the native page in place when the app window is inactive", () => {
  const page = host({ left: 10, top: 20, right: 110, bottom: 120 });
  const hidden = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
  try {
    expect(visibleBrowserBounds(page)).toEqual({ x: 10, y: 20, width: 100, height: 100 });
  } finally {
    hidden.mockRestore();
  }
});

it("rounds the corners the page meets inside a rounded pane", () => {
  const pane = document.createElement("div");
  pane.dataset.browserCornerClip = "";
  document.body.append(pane);
  place(pane, { left: 0, top: 0, right: 500, bottom: 400 });
  styles.set(pane, {
    paddingTop: "2px",
    borderTopWidth: "1px",
    "border-top-left-radius": "12px",
    "border-top-right-radius": "12px",
    "border-bottom-right-radius": "12px",
    "border-bottom-left-radius": "12px",
  });
  const page = document.createElement("div");
  pane.append(page);
  place(page, { left: 0, top: 3, right: 500, bottom: 300 });
  expect(visibleBrowserBounds(page)).toEqual({
    x: 0,
    y: 3,
    width: 500,
    height: 297,
    cornerRadii: [9, 9, 0, 0],
  });
});

it("takes the window's seam color and corners from a seam pane", () => {
  const pane = document.createElement("div");
  pane.dataset.browserCornerClip = "seam";
  document.body.append(pane);
  place(pane, { left: 0, top: 0, right: 500, bottom: 400 });
  styles.set(pane, { "--pane-corner-top-left": "14px" });
  pseudo.set(pane, { boxShadow: "rgba(1, 2, 3, 0.5) 0 0, rgb(16, 32, 48) 0 0 0 4px" });
  const page = document.createElement("div");
  pane.append(page);
  place(page, { left: 0, top: 0, right: 500, bottom: 400 });
  expect(visibleBrowserBounds(page)).toEqual({
    x: 0,
    y: 0,
    width: 500,
    height: 400,
    cornerRadii: [14, 0, 0, 0],
    cornerColor: "#102030",
  });
  pseudo.set(pane, { backgroundImage: "linear-gradient(rgba(0, 0, 0, 0.1), rgba(0,0,0,0.2))" });
  expect(visibleBrowserBounds(page)!.cornerColor).toBeUndefined();
});

it("fills a borderless browser pane while preserving the outer corner and framed insets", () => {
  const shell = document.createElement("div");
  const edge = document.createElement("div");
  edge.dataset.shellEdge = "";
  const pane = document.createElement("div");
  pane.dataset.browserCornerClip = "seam";
  const page = document.createElement("div");
  document.body.append(shell);
  shell.append(edge, pane);
  pane.append(page);
  place(pane, { left: 100, top: 36, right: 900, bottom: 700 });
  place(page, { left: 100, top: 40, right: 896, bottom: 700 });
  const frame = { paddingTop: "4px", paddingRight: "4px", "--pane-corner-top-right": "16px" };
  styles.set(pane, { ...frame, "--pane-edge": "transparent" });
  expect(visibleBrowserBounds(page)).toEqual({
    x: 100,
    y: 40,
    width: 796,
    height: 660,
    cornerRadii: [0, 12, 0, 0],
  });
  styles.set(pane, frame);
  expect(visibleBrowserBounds(page)).toMatchObject({ x: 100, y: 41, width: 795, height: 658 });
});
