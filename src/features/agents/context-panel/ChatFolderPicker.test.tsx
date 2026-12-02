import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  folder: { folder: "", kind: "scratch", project: null as unknown, loaded: true, failed: false },
  home: null as unknown,
  projects: [] as { path: string }[] | undefined,
  spaceProjects: [] as Record<string, unknown>[],
  store: {
    loadProjects: vi.fn(),
    useProject: vi.fn(),
    use: vi.fn(),
    scratch: vi.fn(),
    choose: vi.fn(),
    addProject: vi.fn(),
  },
  loadSpaceProjects: vi.fn(),
}));

vi.mock("@/features/agents/engines/engines_api", () => ({
  folderName: (path: string) => path.split("/").filter(Boolean).pop() ?? path,
}));
vi.mock("@/features/agents/personal/AgentSpaceField", () => ({ useAgentHomeSpace: () => m.home }));
vi.mock("@/features/agents/projects/chat_projects", () => ({
  useChatProjects: { getState: () => ({ load: m.loadSpaceProjects }) },
  useSpaceChatProjects: () => m.spaceProjects,
}));
vi.mock("@/features/agents/projects/ProjectCloneDialog", () => ({
  ProjectCloneDialog: (props: {
    project: { name: string };
    onClose(): void;
    onCloned(p: unknown): void;
  }) => (
    <div role="dialog" aria-label={`Clone ${props.project.name}`}>
      <button type="button" onClick={() => props.onCloned({ ...props.project, clone: "/c" })}>
        Cloned
      </button>
      <button type="button" onClick={props.onClose}>
        Cancel clone
      </button>
    </div>
  ),
}));
vi.mock("@/features/agents/shared-folders/chat_folder", () => ({
  useChatFolder: () => m.folder,
  useChatFolders: { getState: () => m.store },
  useProjectFolders: () => m.projects,
}));
vi.mock("./project_api", () => ({ errorText: (reason: Error) => reason.message }));

import { NoticeViewport } from "@misty/ui";
import { ChatFolderPicker, ProjectPicker } from "./ChatFolderPicker";

function openMenu(name: RegExp) {
  fireEvent.pointerDown(screen.getByRole("button", { name }), { button: 0, pointerType: "mouse" });
}

beforeEach(() => {
  m.folder = { folder: "", kind: "scratch", project: null, loaded: true, failed: false };
  m.home = null;
  m.projects = [{ path: "/work/site" }, { path: "/work/api" }];
  m.spaceProjects = [];
  for (const fn of Object.values(m.store)) fn.mockReset().mockResolvedValue(undefined);
  m.loadSpaceProjects.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);

describe("ChatFolderPicker", () => {
  it("shows a placeholder until the chat's folder is known", () => {
    m.folder = { ...m.folder, loaded: false };
    render(<ChatFolderPicker conversationId="c1" />);
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("names a scratch chat and moves it into a known folder", async () => {
    render(<ChatFolderPicker conversationId="c1" />);
    expect(screen.getByText("Scratch")).toBeTruthy();
    openMenu(/Chat folder/);
    expect(m.store.loadProjects).toHaveBeenCalled();
    fireEvent.click(await screen.findByRole("menuitemradio", { name: "api" }));
    expect(m.store.use).toHaveBeenCalledWith("c1", "/work/api");
  });

  it("moves a folder chat back to scratch, or to a chosen folder", async () => {
    m.folder = { ...m.folder, folder: "/elsewhere/notes", kind: "project" };
    render(<ChatFolderPicker conversationId="c1" compact />);
    expect(screen.getByText("notes")).toBeTruthy();
    openMenu(/Chat folder/);
    fireEvent.click(await screen.findByRole("menuitemradio", { name: "Scratch" }));
    expect(m.store.scratch).toHaveBeenCalledWith("c1");
    openMenu(/Chat folder/);
    fireEvent.click(await screen.findByRole("menuitem", { name: /Choose a folder/ }));
    expect(m.store.choose).toHaveBeenCalledWith("c1");
  });

  it("puts the chat in a Space project it has a clone of, and asks to clone one it hasn't", async () => {
    m.home = { id: "space-1", space: { name: "Team" } };
    m.spaceProjects = [
      { id: "p1", name: "Website", spaceId: "space-1", repo: "o/web", key: "WEB", clone: "/c/web" },
      { id: "p2", name: "Mobile", spaceId: "space-1", repo: "o/app", key: "APP" },
    ];
    render(<ChatFolderPicker conversationId="c1" heading />);
    openMenu(/Chat folder/);
    expect(m.loadSpaceProjects).toHaveBeenCalledWith("space-1");
    fireEvent.click(await screen.findByRole("menuitemradio", { name: "Website" }));
    expect(m.store.useProject).toHaveBeenCalledWith("c1", {
      spaceId: "space-1",
      projectId: "p1",
      repo: "o/web",
      key: "WEB",
      name: "Website",
    });
    openMenu(/Chat folder/);
    fireEvent.click(await screen.findByRole("menuitemradio", { name: "Mobile" }));
    fireEvent.click(await screen.findByRole("button", { name: "Cloned" }));
    expect(m.store.useProject).toHaveBeenLastCalledWith(
      "c1",
      expect.objectContaining({ projectId: "p2" }),
    );
    expect(screen.queryByRole("dialog", { name: "Clone Mobile" })).toBeNull();
  });

  it("names the project a chat works in, falling back to its repository", () => {
    m.home = { id: "space-1", space: { name: "Team" } };
    m.folder = { ...m.folder, kind: "repo", project: { projectId: "gone", repo: "o/backend" } };
    render(<ChatFolderPicker conversationId="c1" />);
    expect(screen.getByText("backend")).toBeTruthy();
  });

  it("says why a move failed", async () => {
    m.store.use.mockRejectedValue(new Error("Folder is missing"));
    render(
      <>
        <ChatFolderPicker conversationId="c1" />
        <NoticeViewport />
      </>,
    );
    openMenu(/Chat folder/);
    fireEvent.click(await screen.findByRole("menuitemradio", { name: "site" }));
    expect(await screen.findByText("Folder is missing")).toBeTruthy();
  });
});

describe("ProjectPicker", () => {
  it("picks a known folder or a newly added one", async () => {
    const onPick = vi.fn();
    m.store.addProject.mockResolvedValue("/new/thing");
    render(<ProjectPicker value="" onPick={onPick} />);
    expect(screen.getByText("No project")).toBeTruthy();
    openMenu(/Project folder/);
    fireEvent.click(await screen.findByRole("menuitemradio", { name: "site" }));
    expect(onPick).toHaveBeenCalledWith("/work/site");
    openMenu(/Project folder/);
    fireEvent.click(await screen.findByRole("menuitem", { name: /Choose a folder/ }));
    await vi.waitFor(() => expect(onPick).toHaveBeenCalledWith("/new/thing"));
  });

  it("shows the current folder even when it isn't a saved project", () => {
    m.projects = undefined;
    render(<ProjectPicker value="/tmp/loose" onPick={vi.fn()} />);
    expect(screen.getByText("loose")).toBeTruthy();
  });
});
