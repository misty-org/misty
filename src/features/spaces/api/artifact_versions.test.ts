import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  spaceRequest: vi.fn(),
  device: vi.fn(),
  native: vi.fn(),
}));

vi.mock("./api", async (original) => ({
  ...(await original<object>()),
  spaceRequest: mocks.spaceRequest,
  assertStableSpaceAccount: vi.fn(),
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: mocks.device }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.native }));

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
  mocks.native.mockReset();
  mocks.native.mockResolvedValue({ id: "art/1", name: "Plan.md", mime: "text/markdown" });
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
      { path: "/spaces/space-1/artifacts/art%2F1", method: "DELETE", body: undefined },
    ]);
    const headers = sent()[0]!.headers;
    expect(headers.get("X-Misty-Device")).toBe("dev-1");
    expect(headers.get("X-Misty-Device-Name")).toBe(encodeURIComponent("Ana's Mac"));
    expect(mocks.device).toHaveBeenCalledTimes(1);
    expect(mocks.native).toHaveBeenCalledWith("project_artifact_rename", {
      spaceId: SPACE,
      artifactId: "art/1",
      name: "Plan.md",
    });
  });

  it("opens a version's content on this computer", async () => {
    mocks.native.mockImplementation(async (command: string) =>
      command === "project_artifact_content"
        ? new TextEncoder().encode("v2").buffer
        : { id: "art_1", name: "plan.md", mime: "text/markdown" },
    );
    const blob = await artifactsAPI.content(SPACE, "art_1", 2);
    expect(await blob.text()).toBe("v2");
    expect(mocks.native).toHaveBeenCalledWith("project_artifact_content", {
      spaceId: SPACE,
      artifactId: "art_1",
      version: 2,
    });
    expect(mocks.spaceRequest).not.toHaveBeenCalled();
  });
});
