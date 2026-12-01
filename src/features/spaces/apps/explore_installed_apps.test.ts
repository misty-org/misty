import { renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const install = vi.fn(async () => undefined);
const remove = vi.fn();
const navigate = vi.fn();
const installed = vi.hoisted(() => ({
  apps: null as null | { app_id: string; version: string; permissions: string[] }[],
}));
const listed = [{ id: "sketch", name: "Sketch", url: "https://x/s.zip" }];

vi.mock("react-router-dom", () => ({ useNavigate: () => navigate }));
vi.mock("./use_installed_apps", () => ({
  useInstalledApps: () => ({ apps: installed.apps, error: "", reload: vi.fn(), install, remove }),
  useAppDownloads: () => ({ sketch: { received: 1, total: 2 } }),
}));
vi.mock("./third_party_apps", () => ({
  useRegistryApps: () => listed,
  registryApps: () => listed,
  catalogSource: (entry: { url: string }) => ({ url: entry.url, sha256: "abc" }),
}));
vi.mock("./app_permissions", () => ({ permissionLines: { files: "Use your files" } }));

import { useExploreInstalledApps } from "./explore_installed_apps";

beforeEach(() => {
  installed.apps = [{ app_id: "sketch", version: "1.2.0", permissions: ["files"] }];
  install.mockClear();
  navigate.mockClear();
});

describe("useExploreInstalledApps", () => {
  it("says what is installed, approved and downloading for each app", () => {
    const { result } = renderHook(() => useExploreInstalledApps("s1"));
    expect(result.current.loaded).toBe(true);
    expect(result.current.listed).toBe(listed);
    expect(result.current.versionOf("sketch")).toBe("1.2.0");
    expect(result.current.versionOf("other")).toBeUndefined();
    expect(result.current.approvedOf("sketch")).toEqual(["files"]);
    expect(result.current.approvedOf("other")).toEqual([]);
    expect(result.current.downloadOf("sketch")).toEqual({ received: 1, total: 2 });
    expect(result.current.permissionLine("files")).toBe("Use your files");
    expect(result.current.permissionLine("camera")).toBe("camera");
  });

  it("is not loaded until the installed apps arrive", () => {
    installed.apps = null;
    const { result } = renderHook(() => useExploreInstalledApps("s1"));
    expect(result.current.loaded).toBe(false);
  });

  it("installs from the registry's source when it lists the app", async () => {
    const { result } = renderHook(() => useExploreInstalledApps("s1"));
    await result.current.install("sketch", "2.0.0", ["files"]);
    expect(install).toHaveBeenCalledWith("sketch", "2.0.0", ["files"], {
      url: "https://x/s.zip",
      sha256: "abc",
    });
    await result.current.install("unlisted", "1", []);
    expect(install).toHaveBeenLastCalledWith("unlisted", "1", [], undefined);
  });

  it("opens an app in the Space", () => {
    const { result } = renderHook(() => useExploreInstalledApps("s 1"));
    result.current.open("sketch");
    expect(navigate).toHaveBeenCalledWith("/spaces/s%201/app/sketch");
  });
});
