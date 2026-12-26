import { act, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const getArtifact = vi.hoisted(() => vi.fn());
const announceArtifact = vi.hoisted(() => vi.fn());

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
    rename: vi.fn(),
  },
}));

vi.mock("@/features/spaces/artifacts/artifact_events", () => ({
  announceArtifact,
  onArtifactChange: () => () => undefined,
}));

vi.mock("@/features/spaces/artifacts/artifact_handoff", () => ({
  getPendingArtifact: () => null,
  isPendingArtifactId: () => false,
  peekArtifact: () => null,
}));

vi.mock("@/features/spaces/docs/DocsEditorView", () => ({
  DocsEditorView: ({ artifact }: { artifact: { name: string } }) => (
    <div data-testid="docs-editor">{artifact.name}</div>
  ),
}));

import { DocsPage } from "@/features/spaces/docs/DocsPage";
import { RoomArtifactPage } from "./RoomArtifactPage";
import { publishOfficeEditEvent } from "./office_agent_sync";

function makeArtifact(id: string, name: string) {
  return {
    id,
    space_id: "space-1",
    name,
    mime_type: "application/octet-stream",
    size_bytes: 128,
    created_at: "2026-12-17T00:00:00Z",
    updated_at: "2026-12-17T00:00:00Z",
  };
}

describe("Office live edit event refresh", () => {
  beforeEach(() => {
    getArtifact.mockReset();
    announceArtifact.mockReset();
  });

  it("refreshes RoomArtifactPage without unmounting when a matching office edit arrives", async () => {
    getArtifact
      .mockResolvedValueOnce(makeArtifact("art-1", "Budget.xlsx"))
      .mockResolvedValueOnce(makeArtifact("art-1", "Budget v2.xlsx"));

    render(
      <RoomArtifactPage
        spaceId="space-1"
        artifactId="art-1"
        kind="sheets"
        render={(artifact) => <div data-testid="room-view">{artifact.name}</div>}
      />,
    );

    expect((await screen.findByTestId("room-view")).textContent).toBe("Budget.xlsx");

    act(() => {
      publishOfficeEditEvent({
        spaceId: "space-1",
        domain: "sheets",
        artifactId: "art-1",
        action: "set_cell",
        runId: "run-1",
        timestamp: Date.now(),
      });
    });

    await waitFor(() => {
      expect(screen.getByTestId("room-view").textContent).toBe("Budget v2.xlsx");
    });
    expect(getArtifact).toHaveBeenCalledTimes(2);
    expect(announceArtifact).toHaveBeenCalledWith(
      expect.objectContaining({ name: "Budget v2.xlsx" }),
    );
  });

  it("refreshes DocsPage when a matching docs office edit arrives", async () => {
    getArtifact
      .mockResolvedValueOnce(makeArtifact("doc-1", "Spec.docx"))
      .mockResolvedValueOnce(makeArtifact("doc-1", "Spec updated.docx"));

    render(<DocsPage spaceId="space-1" artifactId="doc-1" />);

    expect((await screen.findByTestId("docs-editor")).textContent).toBe("Spec.docx");

    act(() => {
      publishOfficeEditEvent({
        spaceId: "space-1",
        domain: "docs",
        artifactId: "doc-1",
        action: "insert_text",
        runId: "run-2",
        timestamp: Date.now(),
      });
    });

    await waitFor(() => {
      expect(screen.getByTestId("docs-editor").textContent).toBe("Spec updated.docx");
    });
    expect(getArtifact).toHaveBeenCalledTimes(2);
    expect(announceArtifact).toHaveBeenCalledWith(
      expect.objectContaining({ name: "Spec updated.docx" }),
    );
  });
});
