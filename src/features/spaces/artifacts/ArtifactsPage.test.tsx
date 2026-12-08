import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type { StoreApi, UseBoundStore } from "zustand";

type SpacesState = {
  spaces: unknown[];
  membersBySpace: Record<string, unknown>;
  loadMembers: () => Promise<undefined>;
};
type UserState = { me: { id: string } };

const stores = vi.hoisted(() => ({
  spaces: null as unknown as UseBoundStore<StoreApi<SpacesState>>,
  user: null as unknown as UseBoundStore<StoreApi<UserState>>,
}));

vi.mock("@/features/spaces/api/artifacts", () => ({
  artifactsAPI: {
    list: vi.fn(),
    versions: vi.fn(),
    content: vi.fn(),
    download: vi.fn(),
    remove: vi.fn(),
    rename: vi.fn(),
  },
}));
vi.mock("@/features/agents", () => ({
  spaceAgentsAPI: { list: vi.fn() },
  useProjectStarts: () => ({ makeAgent: vi.fn(), openChat: vi.fn(), ask: vi.fn(), dialog: null }),
}));
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/spaces/tasks/tasks_api", () => ({ tasksAPI: { projects: vi.fn() } }));
vi.mock("@/features/spaces/list/use_spaces_store", async () => {
  const { create: make } = await import("zustand");
  stores.spaces = make<SpacesState>(() => ({
    spaces: [] as unknown[],
    membersBySpace: {} as Record<string, unknown>,
    loadMembers: vi.fn(async () => undefined),
  }));
  return { useSpacesStore: stores.spaces };
});
vi.mock("@/features/account/core", async () => {
  const { create: make } = await import("zustand");
  stores.user = make<UserState>(() => ({ me: { id: "u1" } }));
  return { useUserStore: stores.user };
});

import { spaceAgentsAPI } from "@/features/agents";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import { ArtifactsPage } from "./ArtifactsPage";
import { announceArtifact, onArtifactChange, type ArtifactChange } from "./artifact_events";
import type { Artifact } from "./artifact_types";
import { resetSpaceArtifacts } from "./use_space_artifacts";

const api = vi.mocked(artifactsAPI);

function artifact(id: string, more: Partial<Artifact> = {}): Artifact {
  return {
    id,
    space_id: "s1",
    name: `${id}.txt`,
    mime: "text/plain",
    size: 10,
    current_version: 1,
    version_count: 1,
    agent_id: "",
    thread_id: "",
    project_id: "",
    path: "",
    created_by: "u1",
    updated_by: "u1",
    created_at: "2026-11-01T00:00:00Z",
    updated_at: "2026-11-01T00:00:00Z",
    ...more,
  };
}

let changes: ArtifactChange[] = [];
let stop = () => {};

function show(path = "/spaces/s1/artifacts") {
  render(
    <MemoryRouter initialEntries={[path]}>
      <TooltipProvider>
        <ArtifactsPage spaceId="s1" />
      </TooltipProvider>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  resetSpaceArtifacts();
  localStorage.clear();
  URL.createObjectURL = vi.fn(() => "blob:x");
  URL.revokeObjectURL = vi.fn();
  stores.spaces.setState({
    spaces: [{ id: "s1", role: "member", permissions: [] }],
    membersBySpace: { s1: [{ user_id: "u1", name: "Ana" }] },
  });
  stores.user.setState({ me: { id: "u1" } });
  vi.mocked(spaceAgentsAPI.list).mockResolvedValue({
    agents: [{ agent_id: "ag1", agent_name: "Scout" }],
  } as never);
  vi.mocked(tasksAPI.projects).mockResolvedValue({ projects: [{ id: "p1", name: "Website" }] } as never);
  api.versions.mockResolvedValue([]);
  api.content.mockResolvedValue(new Blob(["text"]));
  api.download.mockResolvedValue(undefined);
  changes = [];
  stop = onArtifactChange((change) => changes.push(change));
});

afterEach(() => {
  stop();
  cleanup();
  resetSpaceArtifacts();
});

describe("ArtifactsPage", () => {
  it("says when the Space has no artifacts yet", async () => {
    api.list.mockResolvedValue([]);
    show();
    expect(await screen.findByText("Make your first artifact")).toBeTruthy();
    expect(api.list).toHaveBeenCalledWith("s1");
  });

  it("says when they can't load, and loads them again", async () => {
    api.list.mockRejectedValueOnce(new Error("Server down"));
    show();
    expect(await screen.findByText("Server down")).toBeTruthy();
    api.list.mockResolvedValueOnce([]);
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Make your first artifact")).toBeTruthy();
  });

  it("lists the artifacts and narrows them by search", async () => {
    api.list.mockResolvedValue([
      artifact("plan", { agent_id: "ag1", project_id: "p1" }),
      artifact("budget", { size: 500 }),
    ]);
    show();
    expect(await screen.findByText("plan.txt")).toBeTruthy();
    expect(screen.getByText("budget.txt")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Search artifacts"), {
      target: { value: "BUD" },
    });
    await waitFor(() => expect(screen.queryByText("plan.txt")).toBeNull());
    expect(screen.getByText("budget.txt")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Search artifacts"), {
      target: { value: "nothing like it" },
    });
    expect(await screen.findByText("No artifacts match")).toBeTruthy();
  });

  it("opens the artifact the address asks for, with its versions", async () => {
    api.list.mockResolvedValue([artifact("plan")]);
    show("/spaces/s1/artifacts?artifact=plan");
    expect(await screen.findByLabelText("Details of plan.txt")).toBeTruthy();
    await waitFor(() => expect(api.versions).toHaveBeenCalledWith("s1", "plan"));
  });

  it("deletes an artifact its maker owns, after asking", async () => {
    api.list.mockResolvedValue([artifact("plan")]);
    api.remove.mockResolvedValue(undefined);
    show();
    const more = await screen.findByRole("button", { name: "Actions for plan.txt" });
    fireEvent.pointerDown(more, { button: 0, pointerType: "mouse" });
    const menu = await screen.findByRole("menu");
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Delete" }));
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(api.remove).toHaveBeenCalledWith("s1", "plan"));
    await waitFor(() => expect(screen.queryByText("plan.txt")).toBeNull());
    expect(changes).toEqual([{ kind: "deleted", spaceId: "s1", id: "plan" }]);
  });

  it("doesn't offer to delete someone else's artifact to a plain member", async () => {
    api.list.mockResolvedValue([artifact("theirs", { created_by: "u2" })]);
    show();
    const more = await screen.findByRole("button", { name: "Actions for theirs.txt" });
    fireEvent.pointerDown(more, { button: 0, pointerType: "mouse" });
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Delete" })).toBeNull();
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Download" }));
    expect(api.download).toHaveBeenCalledWith("s1", expect.objectContaining({ id: "theirs" }));
  });

  it("renames an artifact from its menu", async () => {
    api.list.mockResolvedValue([artifact("plan")]);
    api.rename.mockResolvedValue(artifact("plan", { name: "final.txt" }));
    show();
    const more = await screen.findByRole("button", { name: "Actions for plan.txt" });
    fireEvent.pointerDown(more, { button: 0, pointerType: "mouse" });
    fireEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Rename" }));
    const field = await screen.findByDisplayValue("plan.txt");
    fireEvent.change(field, { target: { value: "final.txt" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.rename).toHaveBeenCalledWith("s1", "plan", "final.txt"));
    expect(await screen.findByText("final.txt")).toBeTruthy();
  });

  it("opens an artifact's details from its menu and shows new ones as they arrive", async () => {
    api.list.mockResolvedValue([artifact("plan")]);
    show();
    const more = await screen.findByRole("button", { name: "Actions for plan.txt" });
    fireEvent.pointerDown(more, { button: 0, pointerType: "mouse" });
    fireEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Details" }));
    expect(await screen.findByLabelText("Details of plan.txt")).toBeTruthy();
    announceArtifact(artifact("fresh", { updated_at: "2026-11-09T00:00:00Z" }));
    expect(await screen.findByText("fresh.txt")).toBeTruthy();
  });
});
