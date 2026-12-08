import { afterEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  openUrl: vi.fn(async () => undefined),
  reveal: vi.fn(async () => undefined),
}));

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: mocks.openUrl,
  revealItemInDir: mocks.reveal,
}));

import {
  installExternalLinkRouting,
  normalizeExternalUrl,
  openExternalLink,
  openSystemExternalLink,
  revealInSystem,
} from "@/shared/platform/open_external_link";

afterEach(() => {
  mocks.openUrl.mockClear();
  document.body.replaceChildren();
});

describe("normalizeExternalUrl", () => {
  it.each([
    "https://mistysys.com/support",
    "http://127.0.0.1:8080/callback",
    "mailto:support@mistysys.com",
  ])("accepts an intended external destination: %s", (url) => {
    expect(normalizeExternalUrl(`  ${url}  `)).toBe(url);
  });

  it.each([
    "file:///etc/passwd",
    "javascript:alert(1)",
    "data:text/html,hello",
    "https://user:password@example.com",
    "not a url",
  ])("rejects an unsafe external destination: %s", (url) => {
    expect(() => normalizeExternalUrl(url)).toThrow();
  });
});

describe("revealInSystem", () => {
  it("shows a file Misty mentions in Finder or Explorer", async () => {
    await revealInSystem("/Users/ana/report.pdf");
    expect(mocks.reveal).toHaveBeenCalledWith("/Users/ana/report.pdf");
  });

  it("shows a file link's file the same way", async () => {
    mocks.reveal.mockClear();
    await openExternalLink("file:///Users/ana/My%20notes.md");
    expect(mocks.reveal).toHaveBeenCalledWith("/Users/ana/My notes.md");
  });
});

describe("openExternalLink", () => {
  it("opens web destinations in the system browser", async () => {
    await openExternalLink("https://example.com/docs");
    expect(mocks.openUrl).toHaveBeenCalledWith("https://example.com/docs");
  });

  it("routes plain absolute anchors to the system browser", async () => {
    const uninstall = installExternalLinkRouting();
    document.body.innerHTML = '<a href="https://example.com/help" target="_blank">Help</a>';
    document.querySelector<HTMLAnchorElement>("a")?.click();
    await vi.waitFor(() =>
      expect(mocks.openUrl).toHaveBeenCalledWith("https://example.com/help"),
    );
    uninstall();
  });

  it("opens mail links and middle-clicks the same way", async () => {
    await openSystemExternalLink("mailto:support@mistysys.com");
    expect(mocks.openUrl).toHaveBeenCalledWith("mailto:support@mistysys.com");
    const uninstall = installExternalLinkRouting();
    document.body.innerHTML = '<a href="https://example.com/help">Help</a>';
    document
      .querySelector("a")!
      .dispatchEvent(new MouseEvent("auxclick", { button: 1, bubbles: true, cancelable: true }));
    await vi.waitFor(() =>
      expect(mocks.openUrl).toHaveBeenCalledWith("https://example.com/help"),
    );
    uninstall();
  });
});
