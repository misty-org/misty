import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
const openExternalLink = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink }));

import { WebTabMenu, zoomText } from "./WebTabMenu";

beforeEach(() => {
  Element.prototype.scrollIntoView ??= () => undefined;
  openExternalLink.mockReset().mockResolvedValue(undefined);
  invoke
    .mockReset()
    .mockImplementation(async (command: string) =>
      command === "browser_history_recent"
        ? [{ url: "https://recent.example/", title: "Recent page" }]
        : undefined,
    );
});

afterEach(cleanup);

function menu(extra: Partial<Parameters<typeof WebTabMenu>[0]> = {}) {
  const props = {
    url: "https://example.com/",
    zoom: 1,
    live: true,
    onFind: vi.fn(),
    onZoom: vi.fn(),
    onGo: vi.fn(),
    onPrint: vi.fn(),
    onSavePage: vi.fn(),
    onPictureInPicture: vi.fn(),
    onInspect: vi.fn(),
    onTranslate: vi.fn(),
    onAnnotate: vi.fn(),
    onShowHistory: vi.fn(),
    ...extra,
  };
  render(<WebTabMenu {...props} />);
  fireEvent.keyDown(screen.getByRole("button", { name: "More" }), { key: "Enter" });
  return props;
}

const item = (name: string) => screen.getByRole("menuitem", { name });

it("writes zoom as a percentage", () => {
  expect(zoomText(1.25)).toBe("125%");
  expect(zoomText(0.67)).toBe("67%");
});

it("runs the page's tools", () => {
  for (const [name, handler] of [
    ["Find on page", "onFind"],
    ["Translate page", "onTranslate"],
    ["Annotate page", "onAnnotate"],
    ["Picture in picture", "onPictureInPicture"],
    ["Save page", "onSavePage"],
    ["Print", "onPrint"],
    ["Web Inspector", "onInspect"],
  ] as const) {
    const props = menu();
    fireEvent.click(item(name));
    expect(props[handler]).toHaveBeenCalled();
    cleanup();
  }
});

it("keeps the page's tools off while the page isn't live or off the web", () => {
  menu({ live: false, url: "about:blank", onTranslate: undefined });
  expect(screen.queryByRole("menuitem", { name: "Translate page" })).toBeNull();
  for (const name of ["Find on page", "Annotate page", "Print", "Copy link", "Save page"])
    expect(item(name).getAttribute("aria-disabled")).toBe("true");
});

it("copies the link and opens it in the default browser", async () => {
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  menu();
  fireEvent.click(item("Copy link"));
  expect(writeText).toHaveBeenCalledWith("https://example.com/");
  cleanup();
  menu();
  fireEvent.click(item("Open in default browser"));
  expect(openExternalLink).toHaveBeenCalledWith("https://example.com/");
});

it("picks a zoom level", async () => {
  const props = menu({ zoom: 1.25 });
  fireEvent.keyDown(item("Zoom 125%"), { key: "ArrowRight" });
  fireEvent.click(await screen.findByRole("menuitemradio", { name: "150%" }));
  expect(props.onZoom).toHaveBeenCalledWith(1.5);
});

it("lists recent pages and clears history after asking", async () => {
  const props = menu();
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("browser_history_recent", { request: { limit: 10 } }),
  );
  fireEvent.keyDown(item("History"), { key: "ArrowRight" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Recent page" }));
  expect(props.onGo).toHaveBeenCalledWith("https://recent.example/");
  cleanup();

  const second = menu();
  fireEvent.keyDown(item("History"), { key: "ArrowRight" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Show all history" }));
  expect(second.onShowHistory).toHaveBeenCalled();
  cleanup();

  menu();
  fireEvent.keyDown(item("History"), { key: "ArrowRight" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Clear history" }));
  expect(await screen.findByText("Clear your browsing history?")).toBeTruthy();
  expect(invoke).not.toHaveBeenCalledWith("browser_history_clear");
  fireEvent.click(screen.getByRole("button", { name: "Clear" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("browser_history_clear"));
});
