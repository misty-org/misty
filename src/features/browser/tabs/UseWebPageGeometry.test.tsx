import { act, cleanup, render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const windows = vi.hoisted(() => ({
  moving: false,
  settled: [] as (() => void)[],
  browserRuntimeResumeEvent: "misty:browser-runtime-resume",
  isBrowserLayoutMoving: () => windows.moving,
  onBrowserSettled: vi.fn((listener: () => void) => {
    windows.settled.push(listener);
    return () => undefined;
  }),
  lastBounds: new Map<string, string>(),
}));
const pages = vi.hoisted(() => ({
  showAdoptedBrowserPage: vi.fn(),
  hideAdoptedBrowserPage: vi.fn(),
}));
const bounds = vi.hoisted(() => ({ visibleBrowserBounds: vi.fn() }));
vi.mock("@/features/app-windows", () => windows);
vi.mock("@/shared/hooks/use_app_zoom", () => ({ appZoomChangedEvent: "misty:app-zoom-changed" }));
vi.mock("@/features/browser/webviews/browser_adopted_pages", () => pages);
vi.mock("@/features/browser/webviews/browser_host_bounds", () => bounds);

import { hostShown, useWebPageGeometry, webPageKey } from "./use_web_page_geometry";

const place = { x: 0, y: 54, width: 800, height: 600 };

function Page(props: { viewId: string; hidden?: boolean }) {
  const host = useRef<HTMLDivElement>(null);
  useWebPageGeometry(host, props.viewId);
  return <div ref={host} hidden={props.hidden} />;
}

const frame = () =>
  act(async () => {
    await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
  });

beforeEach(() => {
  windows.moving = false;
  windows.settled = [];
  windows.lastBounds.clear();
  pages.showAdoptedBrowserPage.mockReset().mockResolvedValue(undefined);
  pages.hideAdoptedBrowserPage.mockReset().mockResolvedValue(undefined);
  bounds.visibleBrowserBounds.mockReset().mockReturnValue(place);
});

afterEach(cleanup);

it("keys a page by its view", () => {
  expect(webPageKey("page-1")).toBe("web-page:page-1");
});

it("counts a host as shown unless a kept tab or hidden parent holds it", () => {
  const outer = document.createElement("div");
  const host = document.createElement("div");
  outer.append(host);
  expect(hostShown(host)).toBe(true);
  outer.dataset.tabKept = "";
  expect(hostShown(host)).toBe(false);
});

it("puts the page where its host is and hides it when the host goes", async () => {
  const { rerender } = render(<Page viewId="page-1" />);
  await frame();
  expect(pages.showAdoptedBrowserPage).toHaveBeenCalledWith("page-1", "web-page:page-1", place);
  rerender(<Page viewId="page-1" hidden />);
  window.dispatchEvent(new Event("resize"));
  await frame();
  expect(pages.hideAdoptedBrowserPage).toHaveBeenCalledWith("page-1");
  cleanup();
  await act(async () => {
    await Promise.resolve();
  });
  expect(pages.hideAdoptedBrowserPage).toHaveBeenCalledTimes(2);
});

it("waits while the layout moves and places the page once it settles", async () => {
  windows.moving = true;
  render(<Page viewId="page-1" />);
  await frame();
  expect(pages.showAdoptedBrowserPage).not.toHaveBeenCalled();
  windows.moving = false;
  windows.settled.forEach((listener) => listener());
  await frame();
  expect(pages.showAdoptedBrowserPage).toHaveBeenCalledTimes(1);
});

it("places the page again as the window scrolls, zooms or resumes", async () => {
  render(<Page viewId="page-1" />);
  await frame();
  for (const event of ["misty:browser-runtime-resume", "misty:app-zoom-changed"]) {
    window.dispatchEvent(new Event(event));
    await frame();
  }
  document.dispatchEvent(new Event("scroll", { bubbles: true }));
  await frame();
  expect(pages.showAdoptedBrowserPage).toHaveBeenCalledTimes(4);
});

it("asks for a fresh layout when the workspace's geometry changes", async () => {
  render(<Page viewId="page-1" />);
  windows.lastBounds.set("page-1", "old");
  const resumed = vi.fn();
  window.addEventListener("misty:browser-runtime-resume", resumed);
  window.dispatchEvent(new Event("misty:workspace-geometry-changed"));
  window.removeEventListener("misty:browser-runtime-resume", resumed);
  expect(windows.lastBounds.has("page-1")).toBe(false);
  expect(resumed).toHaveBeenCalled();
});

it("does nothing without a page", async () => {
  render(<Page viewId="" />);
  await frame();
  expect(pages.showAdoptedBrowserPage).not.toHaveBeenCalled();
});
