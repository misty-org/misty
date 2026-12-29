import { act, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const getArtifact = vi.hoisted(() => vi.fn());

vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<Record<string, unknown>>()),
  useWorkspaceViewTitle: () => undefined,
}));

vi.mock("@/shared/lib/workspace_title_port", () => ({
  useWorkspaceViewTitleSafe: () => undefined,
}));

vi.mock("@/features/spaces/api/artifacts", () => ({
  artifactsAPI: {
    get: getArtifact,
    open: async (wire: unknown) => wire,
    rename: vi.fn(),
  },
}));

vi.mock("@/features/spaces/docs/DocsEditorView", () => ({
  DocsEditorView: ({ artifact }: { artifact: { name: string } }) => (
    <div data-testid="docs-editor">{artifact.name}</div>
  ),
}));

import { dispatchArtifactEvent } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { DocsPage } from "@/features/spaces/docs/DocsPage";
import { RoomArtifactPage } from "./RoomArtifactPage";

function makeArtifact(id: string, name: string, version = 1) {
  return {
    id,
    space_id: "space-1",
    name,
    mime: "application/octet-stream",
    size: 128,
    current_version: version,
    created_at: "2026-12-17T00:00:00Z",
    updated_at: "2026-12-17T00:00:00Z",
  } as Artifact;
}

const agentSaved = async (artifact: Artifact) => {
  dispatchArtifactEvent({
    id: 7,
    space_id: "space-1",
    type: "artifact.changed",
    payload: { artifact, by_agent: true },
    created_at: "2026-12-17T00:00:00Z",
  });
  await Promise.resolve();
};

describe("an open file that an agent changes", () => {
  beforeEach(() => {
    getArtifact.mockReset();
  });

  it("refreshes RoomArtifactPage without unmounting", async () => {
    getArtifact.mockResolvedValueOnce(makeArtifact("art-1", "Budget.xlsx"));

    render(
      <RoomArtifactPage
        spaceId="space-1"
        artifactId="art-1"
        kind="sheets"
        render={(artifact) => <div data-testid="room-view">{artifact.name}</div>}
      />,
    );

    const view = await screen.findByTestId("room-view");
    expect(view.textContent).toBe("Budget.xlsx");

    await act(() => agentSaved(makeArtifact("art-1", "Budget v2.xlsx", 2)));

    expect(screen.getByTestId("room-view")).toBe(view);
    expect(view.textContent).toBe("Budget v2.xlsx");
    expect(getArtifact).toHaveBeenCalledTimes(1);
  });

  it("refreshes DocsPage without unmounting", async () => {
    getArtifact.mockResolvedValueOnce(makeArtifact("doc-1", "Spec.docx"));

    render(<DocsPage spaceId="space-1" artifactId="doc-1" />);

    const view = await screen.findByTestId("docs-editor");
    expect(view.textContent).toBe("Spec.docx");

    await act(() => agentSaved(makeArtifact("doc-1", "Spec updated.docx", 2)));

    expect(screen.getByTestId("docs-editor")).toBe(view);
    expect(view.textContent).toBe("Spec updated.docx");
    expect(getArtifact).toHaveBeenCalledTimes(1);
  });
});
