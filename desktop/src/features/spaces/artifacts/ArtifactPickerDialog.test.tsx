import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";

vi.mock("@/features/spaces/api/artifacts", () => ({ artifactsAPI: { list: vi.fn() } }));
vi.mock("@/features/file-access", () => ({ FileNameIcon: () => null }));

import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { ArtifactPickerDialog } from "./ArtifactPickerDialog";
import type { Artifact } from "./artifactTypes";
import { resetSpaceArtifacts } from "./useSpaceArtifacts";

const api = vi.mocked(artifactsAPI);

function artifact(id: string, name: string, mime: string): Artifact {
  return {
    id,
    space_id: "s1",
    name,
    mime,
    size: 10,
    current_version: 1,
    version_count: 1,
    open: true,
    shared: true,
    project_id: "",
    path: "",
    created_by: "u1",
    updated_by: "u1",
    created_at: "2026-11-01T00:00:00Z",
    updated_at: "2026-11-01T00:00:00Z",
  };
}

const list = [
  artifact("a", "shot.png", "image/png"),
  artifact("b", "clip.mp4", "video/mp4"),
  artifact("c", "photo.jpg", "image/jpeg"),
];

function show(props: Partial<Parameters<typeof ArtifactPickerDialog>[0]> = {}) {
  const onPick = vi.fn();
  const onCancel = vi.fn();
  render(
    <TooltipProvider>
      <ArtifactPickerDialog
        spaceId="s1"
        title="Add a picture"
        multiple={false}
        onPick={onPick}
        onCancel={onCancel}
        {...props}
      />
    </TooltipProvider>,
  );
  return { onPick, onCancel };
}

const row = (name: string) =>
  screen.getByText(name).closest("[role=row]") ?? screen.getByText(name);

beforeEach(() => {
  api.list.mockReset();
  resetSpaceArtifacts();
});

afterEach(() => {
  cleanup();
  resetSpaceArtifacts();
});

describe("ArtifactPickerDialog", () => {
  it("lists only the kinds it accepts and narrows them by search", async () => {
    api.list.mockResolvedValue(list);
    show({ accept: ["image/*"] });
    expect(await screen.findByText("shot.png")).toBeTruthy();
    expect(screen.getByText("photo.jpg")).toBeTruthy();
    expect(screen.queryByText("clip.mp4")).toBeNull();
    fireEvent.change(screen.getByLabelText("Search artifacts"), { target: { value: "PHOTO" } });
    await waitFor(() => expect(screen.queryByText("shot.png")).toBeNull());
    fireEvent.change(screen.getByLabelText("Search artifacts"), { target: { value: "zzz" } });
    expect(await screen.findByText("Nothing matches")).toBeTruthy();
  });

  it("picks one artifact and hands it back", async () => {
    api.list.mockResolvedValue(list);
    const { onPick } = show({ action: "Use" });
    await screen.findByText("shot.png");
    const use = screen.getByRole("button", { name: "Use" });
    expect(use.hasAttribute("disabled")).toBe(true);
    fireEvent.click(row("shot.png"));
    fireEvent.click(row("clip.mp4"));
    await waitFor(() => expect(use.hasAttribute("disabled")).toBe(false));
    fireEvent.click(use);
    expect(onPick).toHaveBeenCalledWith([expect.objectContaining({ id: "b" })]);
  });

  it("picks several, up to its most", async () => {
    api.list.mockResolvedValue(list);
    const { onPick } = show({ multiple: true, most: 2 });
    await screen.findByText("shot.png");
    fireEvent.click(row("shot.png"));
    fireEvent.click(row("clip.mp4"));
    fireEvent.click(row("photo.jpg"));
    expect(await screen.findByText("2 picked")).toBeTruthy();
    fireEvent.click(row("clip.mp4"));
    await waitFor(() => expect(screen.queryByText("2 picked")).toBeNull());
    fireEvent.click(row("photo.jpg"));
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    expect(onPick.mock.calls[0]![0].map((each: Artifact) => each.id)).toEqual(["a", "c"]);
  });

  it("says when there are none, or they can't load, and cancels", async () => {
    api.list.mockResolvedValueOnce([]);
    const first = show();
    expect(await screen.findByText("No artifacts yet")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(first.onCancel).toHaveBeenCalled();
    cleanup();
    resetSpaceArtifacts();
    api.list.mockRejectedValueOnce(new Error("Down"));
    show();
    expect(await screen.findByText("Down")).toBeTruthy();
    api.list.mockResolvedValueOnce(list);
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("shot.png")).toBeTruthy();
  });
});
