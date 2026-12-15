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
  vi.mocked(tasksAPI.projects).mockResolvedValue({
    projects: [{ id: "p1", name: "Website" }],
  } as never);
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

const openMenu = async (name: string) => {
  const [more] = await screen.findAllByRole("button", { name: `Actions for ${name}` });
  fireEvent.pointerDown(more!, { button: 0, pointerType: "mouse" });
  return screen.findByRole("menu");
};

describe("ArtifactsPage", () => {
  it("says when the Space has nothing in its library yet", async () => {
    api.list.mockResolvedValue([]);
    show();
    expect(await screen.findByText("Nothing in your library yet")).toBeTruthy();
    expect(api.list).toHaveBeenCalledWith("s1");
  });

  it("says when they can't load, and loads them again", async () => {
    api.list.mockRejectedValueOnce(new Error("Server down"));
    show();
    expect(await screen.findByText("Server down")).toBeTruthy();
    api.list.mockResolvedValueOnce([]);
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Nothing in your library yet")).toBeTruthy();
  });

  it("lists the artifacts and narrows them by search", async () => {
    api.list.mockResolvedValue([
      artifact("plan", { agent_id: "ag1", project_id: "p1" }),
      artifact("budget", { size: 500 }),
    ]);
    show();
    expect((await screen.findAllByText("plan.txt")).length).toBeGreaterThan(0);
    expect(screen.getAllByText("budget.txt").length).toBeGreaterThan(0);
    fireEvent.change(screen.getByLabelText("Search the library"), {
      target: { value: "BUD" },
    });
    await waitFor(() => expect(screen.queryByText("plan.txt")).toBeNull());
    expect(screen.getAllByText("budget.txt").length).toBeGreaterThan(0);
    fireEvent.change(screen.getByLabelText("Search the library"), {
      target: { value: "nothing like it" },
    });
    expect(await screen.findByText("No items match")).toBeTruthy();
  });

  it("highlights only the clicked copy when a file appears twice", async () => {
    api.list.mockResolvedValue([artifact("plan")]);
    show();
    const [recent, all] = await screen.findAllByText("plan.txt");
    fireEvent.click(recent!, { detail: 1 });
    expect(recent!.closest("[data-selected]")).toBeTruthy();
    expect(all!.closest("[data-selected]")).toBeNull();
    fireEvent.click(all!, { detail: 1 });
    expect(recent!.closest("[data-selected]")).toBeNull();
    expect(all!.closest("[data-selected]")).toBeTruthy();
    expect(screen.getByLabelText("Details of plan.txt")).toBeTruthy();
  });

  it("keeps the details prompt in the right column when a selection clears", async () => {
    api.list.mockResolvedValue([artifact("plan")]);
    show();
    const [item] = await screen.findAllByText("plan.txt");
    const prompt = screen.getByText("Select an artifact");
    expect(prompt.closest('[data-slot="framed-page-column"]')?.getAttribute("data-side")).toBe(
      "end",
    );
    expect(api.versions).not.toHaveBeenCalled();
    fireEvent.click(item!, { detail: 1 });
    expect(screen.queryByText("Select an artifact")).toBeNull();
    fireEvent.change(screen.getByLabelText("Search the library"), { target: { value: "budget" } });
    expect(screen.getByText("Select an artifact")).toBeTruthy();
    expect(screen.queryByLabelText("Details of plan.txt")).toBeNull();
  });

  it("shows a picked artifact's details, with its versions", async () => {
    api.list.mockResolvedValue([artifact("plan")]);
    show();
    const [item] = await screen.findAllByText("plan.txt");
    fireEvent.click(item!, { detail: 1 });
    expect(await screen.findByLabelText("Details of plan.txt")).toBeTruthy();
    await waitFor(() => expect(api.versions).toHaveBeenCalledWith("s1", "plan"));
  });

  it("deletes an artifact its maker owns, after asking", async () => {
    api.list.mockResolvedValue([artifact("plan")]);
    api.remove.mockResolvedValue(undefined);
    show();
    const menu = await openMenu("plan.txt");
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
    const menu = await openMenu("theirs.txt");
    expect(within(menu).queryByRole("menuitem", { name: "Delete" })).toBeNull();
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Download" }));
    expect(api.download).toHaveBeenCalledWith("s1", expect.objectContaining({ id: "theirs" }));
  });

  it("renames an artifact from its menu", async () => {
    api.list.mockResolvedValue([artifact("plan")]);
    api.rename.mockResolvedValue(artifact("plan", { name: "final.txt" }));
    show();
    const menu = await openMenu("plan.txt");
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Rename" }));
    const field = await screen.findByDisplayValue("plan.txt");
    fireEvent.change(field, { target: { value: "final.txt" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.rename).toHaveBeenCalledWith("s1", "plan", "final.txt"));
    expect((await screen.findAllByText("final.txt")).length).toBeGreaterThan(0);
  });

  it("shows new artifacts as they arrive", async () => {
    api.list.mockResolvedValue([artifact("plan")]);
    show();
    await screen.findAllByText("plan.txt");
    announceArtifact(artifact("fresh", { updated_at: "2026-11-09T00:00:00Z" }));
    expect((await screen.findAllByText("fresh.txt")).length).toBeGreaterThan(0);
  });
});
