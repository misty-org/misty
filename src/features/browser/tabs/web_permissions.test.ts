import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import {
  addPermissionAsk,
  answerPermission,
  askedFor,
  dropPermissionAsks,
  readSitePermissions,
  setSitePermission,
  useWebPermissionAsks,
} from "./web_permissions";

const ask = (id: string, page = "page-1") => ({
  id,
  page,
  origin: "https://meet.example.com",
  kinds: ["camera" as const],
});

beforeEach(() => {
  invoke.mockReset().mockResolvedValue(undefined);
  useWebPermissionAsks.setState({ asks: [] });
});

describe("asking a site's permission", () => {
  it("lists each ask until it is answered, then sends the answer", () => {
    addPermissionAsk(ask("a"));
    addPermissionAsk(ask("b"));
    expect(useWebPermissionAsks.getState().asks.map((item) => item.id)).toEqual(["a", "b"]);
    answerPermission("a", true, true);
    expect(useWebPermissionAsks.getState().asks.map((item) => item.id)).toEqual(["b"]);
    expect(invoke).toHaveBeenCalledWith("browser_site_permission_answer", {
      request: { id: "a", allow: true, remember: true },
    });
  });

  it("refuses every ask of a page that goes away", () => {
    addPermissionAsk(ask("a", "page-1"));
    addPermissionAsk(ask("b", "page-2"));
    addPermissionAsk(ask("c", "page-1"));
    dropPermissionAsks("page-1");
    expect(useWebPermissionAsks.getState().asks.map((item) => item.id)).toEqual(["b"]);
    expect(invoke).toHaveBeenCalledWith("browser_site_permission_answer", {
      request: { id: "a", allow: false, remember: false },
    });
    expect(invoke).toHaveBeenCalledWith("browser_site_permission_answer", {
      request: { id: "c", allow: false, remember: false },
    });
  });

  it("keeps going when the answer can't be sent", async () => {
    invoke.mockRejectedValue(new Error("gone"));
    addPermissionAsk(ask("a"));
    expect(() => answerPermission("a", false, false)).not.toThrow();
    await Promise.resolve();
    expect(useWebPermissionAsks.getState().asks).toEqual([]);
  });
});

describe("askedFor", () => {
  it("says what the site wants in words", () => {
    expect(askedFor(["location"])).toBe("know your location");
    expect(askedFor(["camera"])).toBe("use your camera");
    expect(askedFor(["camera", "microphone"])).toBe("use your camera and microphone");
    expect(askedFor(["camera", "microphone", "location"])).toBe(
      "use your camera, microphone and location",
    );
  });
});

describe("a site's remembered permissions", () => {
  it("reads them, or nothing when they can't be read", async () => {
    invoke.mockResolvedValueOnce({ camera: true });
    await expect(readSitePermissions("https://a.com")).resolves.toEqual({ camera: true });
    expect(invoke).toHaveBeenLastCalledWith("browser_site_permissions", {
      request: { origin: "https://a.com" },
    });
    invoke.mockRejectedValueOnce(new Error("no"));
    await expect(readSitePermissions("https://a.com")).resolves.toEqual({});
  });

  it("changes one", async () => {
    await setSitePermission("https://a.com", "microphone", null);
    expect(invoke).toHaveBeenCalledWith("browser_site_permission_set", {
      request: { origin: "https://a.com", kind: "microphone", allow: null },
    });
  });
});
