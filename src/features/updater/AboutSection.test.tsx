import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { AboutSection, LicensesSection } from "./AboutSection";
import { decodeThirdPartyLicenseManifest } from "./api/license_manifest";

const world = vi.hoisted(() => ({ suspend: vi.fn(), open: vi.fn(async (_url: string) => {}) }));
vi.mock("@/features/app-windows", () => ({ setBrowserWebviewsSuspended: world.suspend }));
vi.mock("@/shared/platform/open_external_link", () => ({ openSystemExternalLink: world.open }));
vi.mock("@/features/settings/desktop", () => ({
  DesktopSettingsRow: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

const license = {
  kind: "custom",
  name: "T3 Code",
  version: null,
  license: "MIT",
  bundles: ["Workbench"],
  sourceUrl: "https://github.com/pingdotgg/t3code",
  noticeText: "T3 Tools notice",
};
const manifest = {
  schemaVersion: 1,
  entries: [
    license,
    {
      ...license,
      name: "Terminal",
      license: "Apache-2.0",
      bundles: ["Terminal"],
      noticeText: "Apache License",
    },
  ],
};

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

it("rejects duplicates, malformed manifests and unsafe project links", () => {
  expect(() =>
    decodeThirdPartyLicenseManifest({ ...manifest, entries: [license, license] }),
  ).toThrow(/Duplicate/);
  expect(() => decodeThirdPartyLicenseManifest({ ...manifest, schemaVersion: 2 })).toThrow(
    /Unsupported/,
  );
  for (const sourceUrl of [
    "file:///etc/hosts",
    "https://user:secret@example.com",
    "javascript:alert(1)",
    "http://localhost/",
  ]) {
    expect(() =>
      decodeThirdPartyLicenseManifest({ ...manifest, entries: [{ ...license, sourceUrl }] }),
    ).toThrow(/Invalid/);
  }
});

it("loads only on demand, retries and filters the bundled notices before opening any external link", async () => {
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(new Response("", { status: 503 }))
    .mockResolvedValueOnce(Response.json(manifest));
  vi.stubGlobal("fetch", fetcher);
  const { unmount } = render(<LicensesSection />);
  expect(fetcher).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "View licenses" }));
  expect(world.suspend).toHaveBeenCalledWith(true, "open-source-licenses");
  fireEvent.click(await screen.findByRole("button", { name: "Retry" }));
  await screen.findByRole("button", { name: "T3 Code" });
  expect(fetcher).toHaveBeenCalledWith(
    "/third-party-licenses.json",
    expect.objectContaining({ credentials: "omit", redirect: "error" }),
  );
  fireEvent.change(screen.getByRole("searchbox", { name: "Search open-source licenses" }), {
    target: { value: "t3 workBENCH MIT" },
  });
  expect(screen.queryByRole("button", { name: "Terminal" })).toBeNull();
  const entry = screen.getByRole("button", { name: "T3 Code" });
  fireEvent.click(entry);
  expect(screen.getByText("T3 Tools notice")).toBeTruthy();
  fireEvent.click(entry);
  expect(screen.queryByText("T3 Tools notice")).toBeNull();
  expect(world.open).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "View project source for T3 Code" }));
  expect(world.open).toHaveBeenCalledWith(license.sourceUrl);
  unmount();
  await waitFor(() =>
    expect(world.suspend).toHaveBeenLastCalledWith(false, "open-source-licenses"),
  );
});

it("shows the Misty project as the app source", () => {
  render(<AboutSection />);
  fireEvent.click(screen.getByRole("button", { name: "View source" }));
  expect(world.open).toHaveBeenCalledWith("https://github.com/misty-org/misty");
});
