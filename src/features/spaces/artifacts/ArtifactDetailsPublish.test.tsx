import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { ArtifactDetails } from "./ArtifactDetails";
import type { Artifact, PublishedArtifact } from "./artifact_types";

vi.mock("@/features/spaces/api/artifacts", () => ({
  artifactsAPI: {
    get: vi.fn(async () => ({ versions: [] })),
    versions: vi.fn(async () => []),
    download: vi.fn(),
    restoreVersion: vi.fn(),
    removeVersion: vi.fn(),
    listPublications: vi.fn(async () => ({ publications: [], configured: true })),
    publish: vi.fn(),
    revokePublication: vi.fn(async () => undefined),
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

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(artifactsAPI.listPublications).mockResolvedValue({
    publications: [],
    configured: true,
  });
});

afterEach(() => cleanup());

function makeArtifact(overrides: Partial<Artifact> = {}): Artifact {
  return {
    id: "art-1",
    space_id: "sp-1",
    name: "Notes.md",
    mime: "text/markdown",
    size: 42,
    current_version: 2,
    version_count: 2,
    agent_id: "",
    thread_id: "",
    path: "",
    created_by: "u-1",
    updated_by: "u-1",
    created_at: "2026-12-17T00:00:00Z",
    updated_at: "2026-12-17T00:00:00Z",
    ...overrides,
  };
}

const names = { agent: () => "Scout", project: () => "", member: () => "Alice" };

describe("ArtifactDetails public publishing", () => {
  it("enables Publish to web for Markdown and HTML artifacts without Coming soon", () => {
    render(<ArtifactDetails artifact={makeArtifact()} manages={true} names={names} onClose={vi.fn()} />);

    expect(screen.getByText("Public publishing")).toBeTruthy();
    expect(screen.queryByText("Coming soon")).toBeNull();
    const mdBtn = screen.getByRole("button", { name: "Publish to web" }) as HTMLButtonElement;
    expect(mdBtn.disabled).toBe(false);

    cleanup();
    render(
      <ArtifactDetails
        artifact={makeArtifact({ name: "report.html", mime: "text/html" })}
        manages={true}
        names={names}
        onClose={vi.fn()}
      />,
    );
    const htmlBtn = screen.getByRole("button", { name: "Publish to web" }) as HTMLButtonElement;
    expect(htmlBtn.disabled).toBe(false);
  });

  it("disables Publish to web for non-HTML/Markdown artifacts", () => {
    render(
      <ArtifactDetails
        artifact={makeArtifact({ name: "photo.png", mime: "image/png" })}
        manages={true}
        names={names}
        onClose={vi.fn()}
      />,
    );

    const btn = screen.getByRole("button", { name: "Publish to web" }) as HTMLButtonElement;
    expect(btn.disabled).toBe(true);
    expect(screen.getByText("HTML or Markdown")).toBeTruthy();
  });

  it("loads publications, creates a public link, and revokes it", async () => {
    const created: PublishedArtifact = {
      slug: "a1b2c3d4e5f6a1b2c3d4e5f6",
      space_id: "sp-1",
      artifact_id: "art-1",
      version: 2,
      title: "Release Notes",
      mime: "text/markdown",
      published_by: "u-1",
      created_at: "2026-12-17T00:00:00Z",
      url: "https://artifacts.misty.test/public/p/a1b2c3d4e5f6a1b2c3d4e5f6",
    };
    vi.mocked(artifactsAPI.publish).mockResolvedValue(created);

    render(<ArtifactDetails artifact={makeArtifact()} manages={true} names={names} onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Publish to web" }));

    await waitFor(() => {
      expect(artifactsAPI.listPublications).toHaveBeenCalledWith("sp-1", "art-1");
    });

    fireEvent.change(screen.getByLabelText("Page title"), { target: { value: "Release Notes" } });
    fireEvent.click(screen.getByRole("button", { name: "Create public link" }));

    await waitFor(() => {
      expect(artifactsAPI.publish).toHaveBeenCalledWith("sp-1", "art-1", {
        version: 2,
        title: "Release Notes",
      });
      expect(screen.getByText(created.url)).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Revoke Release Notes" }));
    await waitFor(() => {
      expect(artifactsAPI.revokePublication).toHaveBeenCalledWith("sp-1", "art-1", created.slug);
      expect(screen.queryByText(created.url)).toBeNull();
    });
  });

  it("displays an unconfigured notice when server origin is not set", async () => {
    vi.mocked(artifactsAPI.listPublications).mockResolvedValue({
      publications: [],
      configured: false,
    });

    render(<ArtifactDetails artifact={makeArtifact()} manages={true} names={names} onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Publish to web" }));

    await waitFor(() => {
      expect(screen.getByText(/MISTY_PUBLIC_ARTIFACTS_ORIGIN/)).toBeTruthy();
    });
    const createBtn = screen.getByRole("button", { name: "Create public link" }) as HTMLButtonElement;
    expect(createBtn.disabled).toBe(true);
  });
});
