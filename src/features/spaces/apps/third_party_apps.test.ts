import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  asset: vi.fn((path: string) => path),
  os: "macos",
}));

vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: mocks.asset,
}));
vi.mock("@/shared/platform/desktop_os", () => ({ desktopOs: () => mocks.os }));

import { useRegistry } from "@/native/registry";
import {
  appEntry,
  catalogLogoUrl,
  catalogSource,
  registryApps,
  runsHere,
  type CatalogApp,
} from "./third_party_apps";

function app(id: string, more: Partial<CatalogApp> = {}): CatalogApp {
  return {
    id,
    name: id,
    maker: "Maker",
    upstream: "https://github.com/maker/app",
    license: "MIT",
    version: "1.0.0",
    url: "https://releases.test/app.zip",
    sha256: "abc",
    size: 10,
    logo: "https://logos.test/app.png",
    permissions: [],
    manifest: {},
    add_copies: [],
    strip_top: false,
    ...more,
  };
}

beforeEach(() => {
  mocks.asset.mockReset();
  mocks.asset.mockImplementation((path: string) => path);
  mocks.os = "macos";
  useRegistry.setState({ apps: [app("sketch"), app("notes")] });
});

describe("the registry's apps", () => {
  it("finds an app's entry by its id", () => {
    expect(registryApps().map((entry) => entry.id)).toEqual(["sketch", "notes"]);
    expect(appEntry({ app_id: "notes" })?.id).toBe("notes");
    expect(appEntry({ app_id: "missing" })).toBeUndefined();
  });

  it("says where to fetch an app's build and how to wrap it", () => {
    expect(
      catalogSource(
        app("sketch", { manifest: { name: "Sketch" }, add_copies: [{ from: "a", to: "b" }] }),
      ),
    ).toEqual({
      url: "https://releases.test/app.zip",
      sha256: "abc",
      wrap: {
        manifest: { name: "Sketch" },
        add_copies: [{ from: "a", to: "b" }],
        strip_top: false,
        auto_top: false,
        add_files: [],
      },
    });
  });

  it("runs an app only on the systems it names", () => {
    expect(runsHere(app("a"))).toBe(true);
    expect(runsHere(app("b", { manifest: { platforms: [] } }))).toBe(true);
    expect(runsHere(app("c", { manifest: { platforms: ["windows"] } }))).toBe(false);
    expect(runsHere(app("d", { manifest: { platforms: ["macos", "windows"] } }))).toBe(true);
  });
});

describe("catalogLogoUrl", () => {
  it("loads a web logo through Misty's logo protocol", () => {
    mocks.asset.mockReturnValue("misty-logo://localhost/logo");
    expect(catalogLogoUrl({ logo: "https://logos.test/a.png" })).toBe(
      "misty-logo://localhost/logo?u=https%3A%2F%2Flogos.test%2Fa.png",
    );
  });

  it("keeps a local logo, and a web logo outside the app", () => {
    expect(catalogLogoUrl({ logo: "/logos/a.png" })).toBe("/logos/a.png");
    expect(catalogLogoUrl({ logo: "https://logos.test/a.png" })).toBe("https://logos.test/a.png");
  });
});
