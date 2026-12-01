import { beforeEach, expect, it, vi } from "vitest";

type Handler = (event: { payload: unknown }) => void;
const invoke = vi.hoisted(() => vi.fn());
const listeners = vi.hoisted(() => new Map<string, Handler>());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: Handler) => {
    listeners.set(name, handler);
    return () => undefined;
  }),
}));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));

import {
  actOnPageMedia,
  closePageMedia,
  followPageMedia,
  forgetPageMedia,
  pageMediaKey,
  setPageMuted,
  usePageMedia,
  type PageMedia,
} from "./page_media";

const media = (change: Partial<PageMedia> = {}): PageMedia => ({
  active: true,
  playing: true,
  title: "Song",
  artist: "Band",
  album: "",
  artwork: "",
  duration: 200,
  position: 10,
  canPrevious: false,
  canNext: true,
  canSeek: true,
  ...change,
});

const page = { kind: "browser" as const, id: "page-1" };
const heard = (payload: unknown) => listeners.get("misty://page-media")!({ payload });

beforeEach(async () => {
  invoke.mockReset().mockResolvedValue(undefined);
  usePageMedia.setState({ pages: {}, muted: {}, closed: {} });
  followPageMedia();
  await vi.waitFor(() => expect(listeners.has("misty://page-media")).toBe(true));
});

it("keys a page by its kind and id", () => {
  expect(pageMediaKey({ kind: "app", id: "x" })).toBe("app:x");
});

it("lists a page while it plays and forgets it once it stops being active", () => {
  vi.spyOn(Date, "now").mockReturnValue(1000);
  heard({ ...page, appId: null, spaceId: "space-1", media: media() });
  expect(usePageMedia.getState().pages["browser:page-1"]).toMatchObject({
    kind: "browser",
    id: "page-1",
    appId: undefined,
    spaceId: "space-1",
    startedAt: 1000,
  });
  vi.spyOn(Date, "now").mockReturnValue(5000);
  heard({ ...page, media: media({ position: 20 }) });
  expect(usePageMedia.getState().pages["browser:page-1"]!.startedAt).toBe(1000);
  heard({ ...page, media: media({ playing: false }) });
  heard({ ...page, media: media({ playing: true }) });
  expect(usePageMedia.getState().pages["browser:page-1"]!.startedAt).toBe(5000);
  heard({ ...page, media: media({ active: false }) });
  expect(usePageMedia.getState().pages).toEqual({});
});

it("closes a player by pausing it until it plays again", () => {
  heard({ ...page, media: media() });
  closePageMedia(page);
  expect(usePageMedia.getState().closed).toEqual({ "browser:page-1": true });
  expect(invoke).toHaveBeenCalledWith("page_media_act", {
    request: { page, action: "pause", position: null },
  });
  heard({ ...page, media: media({ playing: false }) });
  expect(usePageMedia.getState().closed).toEqual({ "browser:page-1": true });
  heard({ ...page, media: media({ playing: true }) });
  expect(usePageMedia.getState().closed).toEqual({});
});

it("seeks and skips", () => {
  actOnPageMedia({ ...page, key: "x" } as never, "seekto", 42);
  expect(invoke).toHaveBeenCalledWith("page_media_act", {
    request: { page, action: "seekto", position: 42 },
  });
});

it("mutes and unmutes once the page has done it", async () => {
  setPageMuted(page, true);
  await vi.waitFor(() => expect(usePageMedia.getState().muted).toEqual({ "browser:page-1": true }));
  expect(invoke).toHaveBeenCalledWith("page_media_set_muted", { request: { page, muted: true } });
  setPageMuted(page, false);
  await vi.waitFor(() => expect(usePageMedia.getState().muted).toEqual({}));
  invoke.mockRejectedValue(new Error("gone"));
  setPageMuted(page, true);
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(usePageMedia.getState().muted).toEqual({});
});

it("forgets everything about a closed page", () => {
  heard({ ...page, media: media() });
  usePageMedia.setState({ muted: { "browser:page-1": true }, closed: { "browser:page-1": true } });
  forgetPageMedia(page);
  expect(usePageMedia.getState()).toMatchObject({ pages: {}, muted: {}, closed: {} });
});
