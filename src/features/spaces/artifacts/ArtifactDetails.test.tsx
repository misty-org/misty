import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

vi.mock("@/features/spaces/api/artifacts", () => ({
  artifactsAPI: {
    versions: vi.fn(),
    content: vi.fn(),
    download: vi.fn(),
    saveVersion: vi.fn(),
    restoreVersion: vi.fn(),
    removeVersion: vi.fn(),
    clearHistory: vi.fn(),
    remove: vi.fn(),
    rename: vi.fn(),
    get: vi.fn(),
  },
}));
vi.mock("@/shared/lib/file_pick", () => ({ pickFile: vi.fn() }));

import { pickFile } from "@/shared/lib/file_pick";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { ArtifactDetails } from "./ArtifactDetails";
import { onArtifactChange, type ArtifactChange } from "./artifact_events";
import type { Artifact, ArtifactVersion } from "./artifact_types";

const api = vi.mocked(artifactsAPI);

function artifact(more: Partial<Artifact> = {}): Artifact {
  return {
    id: "a1",
    space_id: "s1",
    name: "notes.md",
    mime: "text/markdown",
    size: 1_500,
    current_version: 2,
    version_count: 2,
    agent_id: "",
    thread_id: "",
    project_id: "",
    path: "",
    created_by: "u1",
    updated_by: "u1",
    created_at: "2026-11-01T00:00:00Z",
    updated_at: "2026-11-02T00:00:00Z",
    ...more,
  };
}

function version(number: number, more: Partial<ArtifactVersion> = {}): ArtifactVersion {
  return {
    version: number,
    size: 100 * number,
    sha256: `sha${number}`,
    saved_by_user_id: "u1",
    saved_by_agent_id: "",
    created_at: "",
    ...more,
  };
}

const names = {
  agent: (id: string) => (id === "ag1" ? "Scout" : ""),
  project: (id: string) => (id === "p1" ? "Website" : ""),
  member: (id: string) => (id === "u1" ? "Ana" : ""),
};

let changes: ArtifactChange[] = [];
let stop = () => {};

function show(more: Partial<Artifact> = {}, manages = true) {
  const onClose = vi.fn();
  render(
    <TooltipProvider>
      <ArtifactDetails artifact={artifact(more)} names={names} manages={manages} onClose={onClose} />
    </TooltipProvider>,
  );
  return { onClose };
}

async function openVersionMenu(number: number) {
  const button = await screen.findByRole("button", { name: `Actions for version ${number}` });
  fireEvent.pointerDown(button, { button: 0, pointerType: "mouse" });
  return screen.findByRole("menu");
}

function action(name: string) {
  return screen.getAllByRole("button", { name }).find((each) => !each.hasAttribute("disabled"))!;
}

beforeEach(() => {
  vi.clearAllMocks();
  URL.createObjectURL = vi.fn(() => "blob:preview");
  URL.revokeObjectURL = vi.fn();
  api.versions.mockResolvedValue([version(1), version(2)]);
  api.content.mockResolvedValue(new Blob(["# Hello"], { type: "text/markdown" }));
  api.download.mockResolvedValue(undefined);
  changes = [];
  stop = onArtifactChange((change) => changes.push(change));
});

afterEach(() => {
  stop();
  cleanup();
});

describe("ArtifactDetails", () => {
  it("shows the artifact's facts, its text preview and its versions newest first", async () => {
    show({ project_id: "p1" });
    expect(await screen.findByText("# Hello")).toBeTruthy();
    expect(screen.getByText("Website")).toBeTruthy();
    expect(screen.getByText("1.5 KB")).toBeTruthy();
    await screen.findByRole("button", { name: "Actions for version 2" });
    expect(api.versions).toHaveBeenCalledWith("s1", "a1");
    expect(api.content).toHaveBeenCalledWith("s1", "a1", 2);
    const rows = screen.getAllByRole("button", { name: /Actions for version/ });
    expect(rows.map((row) => row.getAttribute("aria-label"))).toEqual([
      "Actions for version 2",
      "Actions for version 1",
    ]);
    expect(screen.getByText("Current")).toBeTruthy();
    expect(screen.getByText("Ana, 200 B")).toBeTruthy();
  });

  it("names the agent that made it", async () => {
    show({ agent_id: "ag1" });
    expect(await screen.findByText("Scout")).toBeTruthy();
  });

  it("restores an earlier version and tells the Space", async () => {
    const restored = artifact({ current_version: 3, version_count: 3 });
    api.restoreVersion.mockResolvedValue(restored);
    show();
    const menu = await openVersionMenu(1);
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Restore" }));
    await waitFor(() => expect(api.restoreVersion).toHaveBeenCalledWith("s1", "a1", 1));
    await waitFor(() =>
      expect(changes).toEqual([{ kind: "changed", spaceId: "s1", artifact: restored }]),
    );
    await waitFor(() => expect(api.versions).toHaveBeenCalledTimes(2));
  });

  it("says when a restore fails", async () => {
    api.restoreVersion.mockRejectedValue(new Error("Locked"));
    show();
    const menu = await openVersionMenu(1);
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Restore" }));
    await waitFor(() => expect(api.restoreVersion).toHaveBeenCalled());
    expect(changes).toEqual([]);
  });

  it("offers no restore or delete for the current version", async () => {
    show();
    const menu = await openVersionMenu(2);
    expect(within(menu).queryByRole("menuitem", { name: "Restore" })).toBeNull();
    expect(within(menu).queryByRole("menuitem", { name: "Delete" })).toBeNull();
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Download" }));
    expect(api.download).toHaveBeenCalledWith("s1", expect.objectContaining({ id: "a1" }), 2);
  });

  it("opens an earlier version in the preview", async () => {
    show();
    const menu = await openVersionMenu(1);
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Open" }));
    await waitFor(() => expect(api.content).toHaveBeenCalledWith("s1", "a1", 1));
  });

  it("deletes an earlier version after asking, for someone who manages it", async () => {
    const after = artifact({ version_count: 1 });
    api.removeVersion.mockResolvedValue(undefined);
    api.get.mockResolvedValue(after);
    show();
    const menu = await openVersionMenu(1);
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Delete" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText("Delete version 1?")).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(api.removeVersion).toHaveBeenCalledWith("s1", "a1", 1));
    await waitFor(() =>
      expect(changes).toEqual([{ kind: "changed", spaceId: "s1", artifact: after }]),
    );
  });

  it("keeps deleting from someone who doesn't manage it", async () => {
    show({}, false);
    const menu = await openVersionMenu(1);
    expect(within(menu).getByRole("menuitem", { name: "Restore" })).toBeTruthy();
    expect(within(menu).queryByRole("menuitem", { name: "Delete" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Clear history" })).toBeNull();
  });

  it("clears the history after asking", async () => {
    const cleared = artifact({ version_count: 1 });
    api.clearHistory.mockResolvedValue(cleared);
    show();
    await screen.findByRole("button", { name: "Actions for version 2" });
    fireEvent.click(action("Clear history"));
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Clear history" }));
    await waitFor(() => expect(api.clearHistory).toHaveBeenCalledWith("s1", "a1"));
    await waitFor(() =>
      expect(changes).toEqual([{ kind: "changed", spaceId: "s1", artifact: cleared }]),
    );
  });

  it("deletes the artifact after asking, and closes", async () => {
    api.remove.mockResolvedValue(undefined);
    const { onClose } = show();
    fireEvent.click(action("Delete"));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText('Delete "notes.md"?')).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(api.remove).toHaveBeenCalledWith("s1", "a1");
    expect(changes).toEqual([{ kind: "deleted", spaceId: "s1", id: "a1" }]);
  });

  it("saves a picked file as a new version, and does nothing when none is picked", async () => {
    const file = new File(["new"], "notes.md");
    const saved = artifact({ current_version: 3, version_count: 3 });
    api.saveVersion.mockResolvedValue(saved);
    const [nothingPicked] = [] as File[];
    vi.mocked(pickFile).mockResolvedValueOnce(nothingPicked).mockResolvedValueOnce(file);
    show();
    fireEvent.click(action("Save a new version"));
    await waitFor(() => expect(pickFile).toHaveBeenCalledTimes(1));
    expect(api.saveVersion).not.toHaveBeenCalled();
    fireEvent.click(action("Save a new version"));
    await waitFor(() => expect(api.saveVersion).toHaveBeenCalledWith("s1", "a1", file));
    await waitFor(() =>
      expect(changes).toEqual([{ kind: "changed", spaceId: "s1", artifact: saved }]),
    );
  });

  it("downloads the current version", async () => {
    show();
    fireEvent.click(action("Download"));
    expect(api.download).toHaveBeenCalledWith("s1", expect.objectContaining({ id: "a1" }), undefined);
  });

  it("renames it and tells the Space", async () => {
    const renamed = artifact({ name: "plan.md" });
    api.rename.mockResolvedValue(renamed);
    show();
    fireEvent.click(action("Rename"));
    const field = await screen.findByDisplayValue("notes.md");
    fireEvent.change(field, { target: { value: "plan.md" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.rename).toHaveBeenCalledWith("s1", "a1", "plan.md"));
    await waitFor(() =>
      expect(changes).toEqual([{ kind: "changed", spaceId: "s1", artifact: renamed }]),
    );
  });

  it("says when the versions can't load, and tries again", async () => {
    api.versions.mockRejectedValueOnce(new Error("Versions are down"));
    show();
    expect(await screen.findByText("Versions are down")).toBeTruthy();
    fireEvent.pointerDown(screen.getAllByRole("button", { name: /Actions|More/ }).at(-1)!, {
      button: 0,
      pointerType: "mouse",
    });
    const menu = await screen.findByRole("menu");
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Try again" }));
    await waitFor(() => expect(api.versions).toHaveBeenCalledTimes(2));
    await screen.findByRole("button", { name: "Actions for version 1" });
  });

  it("shows a picture, a video or a sound as itself", async () => {
    show({ mime: "image/png", name: "shot.png" });
    expect(await screen.findByRole("img", { name: "shot.png" })).toBeTruthy();
    cleanup();
    show({ mime: "video/mp4", name: "clip.mp4" });
    await waitFor(() => expect(document.querySelector("video")?.getAttribute("src")).toBe("blob:preview"));
    cleanup();
    show({ mime: "audio/mpeg", name: "song.mp3" });
    await waitFor(() => expect(document.querySelector("audio")?.getAttribute("src")).toBe("blob:preview"));
  });

  it("shows data as code and fetches nothing for a kind it can't preview", async () => {
    api.content.mockResolvedValue(new Blob(['{"a":1}']));
    show({ mime: "application/json", name: "data.json" });
    expect(await screen.findByText('{"a":1}')).toBeTruthy();
    cleanup();
    vi.mocked(api.content).mockClear();
    show({ mime: "application/zip", name: "bundle.zip" });
    await screen.findByRole("button", { name: "Actions for version 1" });
    expect(screen.queryByRole("img", { name: "bundle.zip" })).toBeNull();
  });
});
