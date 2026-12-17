import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createStore } from "zustand";
import { runCardAction } from "./workspace_card_actions";

const f = vi.hoisted(() => ({
  directory: vi.fn(),
  reveal: vi.fn(),
  run: vi.fn(),
  files: vi.fn(),
  scratch: vi.fn(),
  visit: vi.fn(),
  clipboard: vi.fn(),
}));
type Page = { id: string; route: string };
const layout = createStore<{ layout: Page }>(() => ({ layout: { id: "tab", route: "w" } }));
const source = {
  scope: "space",
  account: "person",
  id: "w",
  viewId: "tab",
  root: "/tree",
  run: f.run,
  open: f.files,
};
const target = createStore<{ source?: typeof source }>(() => ({}));
vi.mock("@/features/app-windows", () => ({
  activeLayoutView: (page: Page) => page,
  get useWorkspaceStore() {
    return layout;
  },
}));
vi.mock("@/desktop/shell/DesktopLayout/workbench/worktrees", () => ({
  failureText: String,
  revealWorktree: f.reveal,
}));
vi.mock("./workspace_folder", () => ({ readWorkspaceFolder: f.directory }));
vi.mock("./workspace_start", () => ({ startCreatedWorkspace: f.scratch }));
vi.mock("./files/workspace_file_target", () => ({
  get useFileTarget() {
    return target;
  },
}));
vi.mock("./catalog", () => ({ workspaceRouteId: (route: string) => route }));

beforeEach(() => {
  vi.resetAllMocks();
  layout.setState({ layout: { id: "tab", route: "w" } });
  target.setState({ source: undefined });
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: f.clipboard },
  });
});
afterEach(() => {
  Reflect.deleteProperty(navigator, "clipboard");
});
function send(
  action: Parameters<typeof runCardAction>[2]["action"],
  path: string | undefined = "/tree",
) {
  return runCardAction(
    "space",
    "person",
    { kind: "card", id: "w", action, path },
    () => true,
    f.visit,
  );
}
it("waits only for the selected owner's active view, and only dispatches once", () => {
  send("terminal");
  target.setState({ source: { ...source, scope: "another" } });
  target.setState({ source: { ...source, account: "other" } });
  target.setState({ source: { ...source, viewId: "second" } });
  expect(f.run).not.toHaveBeenCalled();
  target.setState({ source });
  target.setState({ source });
  expect(f.run).toHaveBeenCalledExactlyOnceWith("terminal");
  expect(f.scratch).not.toHaveBeenCalled();
});
it("discards a stale root and never replays actions after switching view", () => {
  send("agent");
  target.setState({ source: { ...source, root: "/other" } });
  target.setState({ source: undefined });
  send("review");
  layout.setState({ layout: { id: "elsewhere", route: "w" } });
  layout.setState({ layout: { id: "tab", route: "w" } });
  target.setState({ source });
  expect(f.run).not.toHaveBeenCalled();
  send("files");
  expect(f.files).toHaveBeenCalledOnce();
});
it("uses the current verified branch without changing views, ignores stale results", async () => {
  f.directory.mockResolvedValue({ path: "/tree", git: { branch: "refs/heads/topic" } });
  const cancel = send("copy-path");
  cancel?.();
  send("copy-branch");
  await vi.waitFor(() => expect(f.clipboard).toHaveBeenCalledExactlyOnceWith("topic"));
  expect(f.directory).toHaveBeenCalledWith("person", "/tree");
  expect(f.visit).not.toHaveBeenCalled();
});
it("only the explicit private terminal action launches a folderless session", () => {
  runCardAction("space", "person", { kind: "card", id: "w", action: "agent" }, () => true, f.visit);
  expect(f.scratch).not.toHaveBeenCalled();
  runCardAction(
    "space",
    "person",
    { kind: "card", id: "w", action: "terminal" },
    () => true,
    f.visit,
  );
  expect(f.scratch).toHaveBeenCalledExactlyOnceWith(
    "space",
    "w",
    undefined,
    "terminal",
    expect.any(Function),
    "",
  );
});
