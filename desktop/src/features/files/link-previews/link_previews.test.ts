import { beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  invoke: vi.fn(),
  on: true,
  account: "acct",
  cache: new Map<string, { body: string; fetchedAt: number }>(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => native.on }));
vi.mock("@/api/client/session", () => ({ readAPIAccountId: () => native.account }));
vi.mock("@/api/cache/api_cache", () => ({
  readAPICache: async (_account: string, key: string) => native.cache.get(key),
  writeAPICache: async (_account: string, key: string, body: string) =>
    void native.cache.set(key, { body, fetchedAt: Date.now() }),
}));

import { knownLinkPreview, loadLinkPreview } from "./api";
import { extractLinks } from "@misty/work/spaces/message_links";
import { configureLinkPreviews, useLinkPreviewSetting } from "./settings";

const preview = (url: string) => ({
  url,
  siteName: "Site",
  title: "Title",
  description: "",
  image: null,
});

beforeEach(() => {
  native.invoke.mockReset();
  native.on = true;
  native.account = "acct";
});

describe("extractLinks", () => {
  it("finds web links, trimming trailing punctuation and unmatched brackets", () => {
    expect(
      extractLinks(
        "See https://example.com/a. And (https://example.com/b) or https://en.wikipedia.org/wiki/Foo_(bar), ok?",
      ),
    ).toEqual([
      "https://example.com/a",
      "https://example.com/b",
      "https://en.wikipedia.org/wiki/Foo_(bar)",
    ]);
  });

  it("skips addresses that can't be previewed, repeats, and stops at the limit", () => {
    expect(
      extractLinks(
        "http://localhost/x http://10.0.0.1/y https://a.io https://a.io https://b.io",
        1,
      ),
    ).toEqual(["https://a.io"]);
    expect(extractLinks("no links here")).toEqual([]);
  });
});

describe("loadLinkPreview", () => {
  it("fetches a preview once, caches it and remembers it", async () => {
    native.invoke.mockResolvedValue(preview("https://one.io"));
    const first = loadLinkPreview("https://one.io");
    const again = loadLinkPreview("https://one.io");
    expect(await first).toEqual(preview("https://one.io"));
    expect(await again).toEqual(preview("https://one.io"));
    expect(native.invoke).toHaveBeenCalledTimes(1);
    expect(native.invoke).toHaveBeenCalledWith("link_preview_fetch", { url: "https://one.io" });
    expect(knownLinkPreview("https://one.io")).toEqual(preview("https://one.io"));
    expect(native.cache.has("link-preview:v1:https://one.io")).toBe(true);
  });

  it("reads a fresh cached preview without fetching", async () => {
    native.cache.set("link-preview:v1:https://two.io", {
      body: JSON.stringify(preview("https://two.io")),
      fetchedAt: Date.now(),
    });
    expect(await loadLinkPreview("https://two.io")).toEqual(preview("https://two.io"));
    expect(native.invoke).not.toHaveBeenCalled();
  });

  it("fetches again past a stale or broken cache entry, and gives nothing when it fails", async () => {
    native.cache.set("link-preview:v1:https://three.io", { body: "null", fetchedAt: 0 });
    native.cache.set("link-preview:v1:https://four.io", { body: "{", fetchedAt: Date.now() });
    native.invoke.mockRejectedValue(new Error("offline"));
    expect(await loadLinkPreview("https://three.io")).toBeNull();
    expect(await loadLinkPreview("https://four.io")).toBeNull();
    expect(native.invoke).toHaveBeenCalledTimes(2);
  });

  it("fetches without a cache when signed out, and nothing outside the app", async () => {
    native.account = "";
    native.invoke.mockResolvedValue(null);
    expect(await loadLinkPreview("https://five.io")).toBeNull();
    native.on = false;
    expect(await loadLinkPreview("https://six.io")).toBeNull();
    expect(native.invoke).toHaveBeenCalledTimes(1);
    expect(knownLinkPreview("https://nowhere.io")).toBeUndefined();
  });
});

describe("link preview setting", () => {
  it("turns previews on and off", () => {
    configureLinkPreviews(false);
    expect(useLinkPreviewSetting.getState().enabled).toBe(false);
    configureLinkPreviews(true);
    expect(useLinkPreviewSetting.getState().enabled).toBe(true);
  });
});
