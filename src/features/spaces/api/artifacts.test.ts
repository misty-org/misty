import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  spaceRequest: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("./api", async (original) => ({
  ...(await original<object>()),
  spaceRequest: mocks.spaceRequest,
  assertStableSpaceAccount: vi.fn(),
}));
vi.mock("@/api/client/device_headers", () => ({ readDeviceHeaders: async () => ({}) }));

import { SpaceRequestError } from "./api";
import { artifactsAPI, mimeOfName } from "./artifacts";

const opened = { id: "art_1", name: "plan.md", mime: "text/markdown", project_id: "prj" };

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockResolvedValue(opened);
  mocks.spaceRequest.mockReset();
});

describe("saving artifacts", () => {
  it("hands the bytes to Misty's native side, which seals them before anything leaves", async () => {
    await artifactsAPI.create("team", "Q3 plan.md", new Blob(["hello"]), {
      project_id: "prj",
      agent_id: "scout",
      thread_id: "th 1",
      path: "out/plan.md",
    });
    const [command, bytes, options] = mocks.invoke.mock.calls[0]!;
    expect(command).toBe("project_artifact_create");
    expect(new TextDecoder().decode(bytes as Uint8Array)).toBe("hello");
    expect((options as { headers: Record<string, string> }).headers).toEqual({
      "x-space": "team",
      "x-project": "prj",
      "x-agent": "scout",
      "x-thread": "th%201",
      "x-path": "out%2Fplan.md",
      "x-name": "Q3%20plan.md",
      "x-mime": "text%2Fmarkdown",
    });
    expect(mocks.spaceRequest).not.toHaveBeenCalled();
  });

  it("saves a new version through the native side too", async () => {
    await artifactsAPI.saveVersion("team", "art_1", new Uint8Array([1, 2]), { agent_id: "scout" });
    const [command, bytes, options] = mocks.invoke.mock.calls[0]!;
    expect(command).toBe("project_artifact_save_version");
    expect(Array.from(bytes as Uint8Array)).toEqual([1, 2]);
    expect((options as { headers: Record<string, string> }).headers).toMatchObject({
      "x-space": "team",
      "x-artifact": "art_1",
      "x-agent": "scout",
      "x-thread": "",
    });
  });

  it("says plainly when the Space is out of storage", async () => {
    mocks.invoke.mockRejectedValue("This Space has no room left for that.");
    await expect(artifactsAPI.saveVersion("team", "art_1", new Blob(["x"]))).rejects.toThrow(
      "This Space is out of storage. Delete some artifacts or versions to make room.",
    );
  });

  it("says why the current version can't be deleted", async () => {
    mocks.spaceRequest.mockRejectedValue(new SpaceRequestError("Conflict", 409, "current_version"));
    await expect(artifactsAPI.removeVersion("team", "art_1", 3)).rejects.toThrow(
      "The current version can't be deleted. Restore another version first.",
    );
  });

  it("says when an artifact is gone", async () => {
    mocks.invoke.mockRejectedValue("That isn't on the server any more.");
    await expect(artifactsAPI.get("team", "art_1")).rejects.toMatchObject({
      status: 404,
      code: "not_found",
    });
  });
});

describe("reading artifacts", () => {
  it("lists a Space's artifacts with the chosen filter, opened on this computer", async () => {
    mocks.invoke.mockResolvedValue([opened]);
    await expect(artifactsAPI.list("team", { agent_id: "scout" })).resolves.toEqual([opened]);
    expect(mocks.invoke).toHaveBeenCalledWith("project_artifacts_list", {
      spaceId: "team",
      projectId: null,
      agentId: "scout",
      threadId: null,
    });
  });

  it("reads a version's bytes only from the native side", async () => {
    mocks.invoke.mockImplementation(async (command: string) =>
      command === "project_artifact_content" ? new TextEncoder().encode("v2").buffer : opened,
    );
    const blob = await artifactsAPI.content("team", "art_1", 2);
    expect(await blob.text()).toBe("v2");
    expect(blob.type).toBe("text/markdown");
    expect(mocks.invoke).toHaveBeenCalledWith("project_artifact_content", {
      spaceId: "team",
      artifactId: "art_1",
      version: 2,
    });
  });

  it("opens what the server sends back after a restore", async () => {
    mocks.spaceRequest.mockResolvedValue({ id: "art_1", meta: "TVNEMQ==" });
    await expect(artifactsAPI.restoreVersion("team", "art_1", 1)).resolves.toEqual(opened);
    expect(mocks.invoke).toHaveBeenCalledWith("project_artifact_open", {
      artifact: { id: "art_1", meta: "TVNEMQ==" },
    });
  });

  it("guesses a file's type from its name", () => {
    expect(mimeOfName("Photo.JPG")).toBe("image/jpeg");
    expect(mimeOfName("notes")).toBe("application/octet-stream");
  });
});
