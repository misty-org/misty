import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  spaceRequest: vi.fn(),
  device: vi.fn(),
  blob: vi.fn(),
  download: vi.fn(),
}));

vi.mock("./api", async (original) => ({
  ...(await original<object>()),
  spaceRequest: mocks.spaceRequest,
  assertStableSpaceAccount: vi.fn(),
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: mocks.device }));
vi.mock("./protected_download", () => ({
  fetchProtectedBlob: mocks.blob,
  downloadProtectedFile: mocks.download,
}));

import { artifactsAPI } from "./artifacts";

const SPACE = "space-1";

const sent = () =>
  mocks.spaceRequest.mock.calls.map(([path, init]) => ({
    path: path as string,
    method: (init as RequestInit | undefined)?.method ?? "GET",
    body: (init as RequestInit | undefined)?.body
      ? JSON.parse(String((init as RequestInit).body))
      : undefined,
    headers: new Headers((init as RequestInit | undefined)?.headers),
  }));

beforeEach(() => {
  mocks.spaceRequest.mockReset();
  mocks.spaceRequest.mockResolvedValue({});
  mocks.blob.mockReset();
  mocks.download.mockReset();
});

describe("an artifact's versions", () => {
  it("lists, restores, removes and clears versions", async () => {
    mocks.device.mockResolvedValue({ id: "dev-1", name: "Ana's Mac" });
    mocks.spaceRequest.mockResolvedValueOnce({ versions: [{ version: 2 }, { version: 1 }] });
    await expect(artifactsAPI.versions(SPACE, "art/1")).resolves.toEqual([
      { version: 2 },
      { version: 1 },
    ]);
    await artifactsAPI.restoreVersion(SPACE, "art/1", 1);
    await artifactsAPI.removeVersion(SPACE, "art/1", 2);
    await artifactsAPI.clearHistory(SPACE, "art/1");
    await artifactsAPI.rename(SPACE, "art/1", "Plan.md");
    await artifactsAPI.remove(SPACE, "art/1");
    expect(sent().map(({ path, method, body }) => ({ path, method, body }))).toEqual([
      { path: "/spaces/space-1/artifacts/art%2F1/versions", method: "GET", body: undefined },
      {
        path: "/spaces/space-1/artifacts/art%2F1/versions/1/restore",
        method: "POST",
        body: undefined,
      },
      { path: "/spaces/space-1/artifacts/art%2F1/versions/2", method: "DELETE", body: undefined },
      { path: "/spaces/space-1/artifacts/art%2F1/versions/clear", method: "POST", body: undefined },
      { path: "/spaces/space-1/artifacts/art%2F1", method: "PATCH", body: { name: "Plan.md" } },
      { path: "/spaces/space-1/artifacts/art%2F1", method: "DELETE", body: undefined },
    ]);
    const headers = sent()[0]!.headers;
    expect(headers.get("X-Misty-Device")).toBe("dev-1");
    expect(headers.get("X-Misty-Device-Name")).toBe(encodeURIComponent("Ana's Mac"));
    expect(mocks.device).toHaveBeenCalledTimes(1);
  });

  it("opens and downloads a version's content", async () => {
    mocks.blob.mockResolvedValue(new Blob(["v2"]));
    await artifactsAPI.content(SPACE, "art_1", 2);
    expect(mocks.blob).toHaveBeenCalledWith("/spaces/space-1/artifacts/art_1/content?version=2");
    await artifactsAPI.download(SPACE, { id: "art_1", name: "plan.md" });
    expect(mocks.download).toHaveBeenCalledWith(
      "/spaces/space-1/artifacts/art_1/content",
      "plan.md",
    );
  });
});
