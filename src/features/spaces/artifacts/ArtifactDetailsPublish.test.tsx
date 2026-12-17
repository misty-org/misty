import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ArtifactDetails } from "./ArtifactDetails";
import type { Artifact } from "./artifact_types";

vi.mock("@/features/spaces/api/artifacts", () => ({
  artifactsAPI: {
    get: vi.fn(async () => ({ versions: [] })),
    versions: vi.fn(async () => []),
    download: vi.fn(),
    restoreVersion: vi.fn(),
    removeVersion: vi.fn(),
  },
}));
vi.mock("./use_artifact_content", () => ({
  useArtifactContent: () => ({ state: "ready", text: "Hello", url: "" }),
  useArtifactThumbs: () => ({}),
}));
vi.mock("@/features/spaces/tasks/TaskFace", () => ({
  PersonOrAgentFace: () => null,
  useTaskPeople: () => ({ members: [] }),
}));

afterEach(() => cleanup());

const artifact = {
  id: "art-1",
  space_id: "sp-1",
  name: "Notes.md",
  mime: "text/markdown",
  size: 42,
  current_version: 1,
  version_count: 1,
  created_by_user_id: "u-1",
  created_at: "2026-12-17T00:00:00Z",
  updated_at: "2026-12-17T00:00:00Z",
} as unknown as Artifact;

describe("ArtifactDetails public publishing placeholder", () => {
  it("renders a clean disabled Coming soon entry for public HTML/Markdown publishing", () => {
    render(
      <ArtifactDetails
        artifact={artifact}
        manages={true}
        names={{ agent: () => "Scout", project: () => "", member: () => "Alice" }}
        onClose={vi.fn()}
      />,
    );

    expect(screen.getByText("Public publishing")).toBeTruthy();
    expect(screen.getByText("Coming soon")).toBeTruthy();
    const btn = screen.getByRole("button", { name: "Publish to web" }) as HTMLButtonElement;
    expect(btn.disabled).toBe(true);
  });
});
