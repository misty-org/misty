import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import {
  useFocusedLine,
  type FocusedLine,
  type LineBlame,
} from "@/features/agents/context-panel/editor/focused_line";
import {
  switchSpaceWindow,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
} from "@/features/app-windows";
import { GitBlameStatus } from "./GitBlameStatus";

const host = vi.hoisted(() => ({ account: "alice", native: true, read: vi.fn() }));
vi.mock("@/features/agents", async () => ({
  ...(await import("@/features/agents/context-panel/editor/focused_line")),
  useAgentAccountId: () => host.account,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => host.account }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => host.native }));
vi.mock("@/native/invoke", () => ({
  invoke: (command: string, args: unknown) =>
    command === "project_line_blame" ? host.read(args) : Promise.resolve(null),
}));

const commit = {
  kind: "commit",
  oid: "ab12ef34864a",
  author: "Ali",
  summary: "Add notes",
  time: 1700000000,
  change: null,
} satisfies LineBlame;
const change = { path: "notes.txt", before: "First\n", after: "Second\n" };
const workspace = useWorkspaceStore.getState;
let current: FocusedLine;
function show() {
  return render(
    <TooltipProvider>
      <GitBlameStatus />
    </TooltipProvider>,
  );
}
const tick = (ms: number) =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
function focus(next: Partial<FocusedLine> | null) {
  act(() => useFocusedLine.setState({ current: next ? { ...current, ...next } : null }));
}

beforeEach(() => {
  vi.useFakeTimers();
  host.account = "alice";
  host.native = true;
  host.read.mockReset().mockResolvedValue(commit);
  workspace().reset();
  switchSpaceWindow("alpha");
  const editor = workspace().addSurface(workspaceSurfaceFromRoute("/spaces/alpha/workbench")!);
  current = {
    path: "/project/notes.txt",
    line: 7,
    dirty: false,
    viewId: editor.id,
    account: host.account,
    spaceId: "alpha",
  };
  useFocusedLine.setState({ current });
});
afterEach(() => {
  cleanup();
  useFocusedLine.setState({ current: null });
  workspace().reset();
  switchSpaceWindow(null);
  vi.useRealTimers();
});

// The diff loads on first open; load it here so the fake clock does not wait on a file.
beforeAll(() => import("./GitBlameChange"));

describe("Git blame status", () => {
  it("debounces cursor movement and reads a unified file comparison only when opened", async () => {
    host.read.mockImplementation(async ({ details }: { details: boolean }) =>
      details ? { ...commit, change } : commit,
    );
    show();
    await tick(200);
    focus({ line: 9 });
    await tick(299);
    expect(host.read).not.toHaveBeenCalled();
    await tick(1);
    const request = { account: "alice", path: current.path, line: 9 };
    expect(host.read).toHaveBeenCalledExactlyOnceWith({ ...request, details: false });
    expect(screen.queryByLabelText("Changes to notes.txt")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /Git blame: Ali/ }));
    await tick(0);
    expect(host.read).toHaveBeenLastCalledWith({ ...request, details: true });
    expect(screen.getByText("Add notes")).toBeTruthy();
    expect(screen.getByLabelText("Changes to notes.txt").getAttribute("data-slot")).toBe(
      "diff-view",
    );
    focus(null);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("ignores results arriving after the cursor changes or the editor clears", async () => {
    let resolve!: (value: LineBlame) => void;
    host.read.mockImplementationOnce(
      () =>
        new Promise((done) => {
          resolve = done;
        }),
    );
    show();
    await tick(300);
    focus({ line: 20 });
    await act(async () => resolve({ ...commit, author: "Stale" }));
    expect(screen.queryByText("Stale")).toBeNull();
    await tick(300);
    expect(screen.getByText("Ali")).toBeTruthy();
    focus({ line: 21 });
    expect(screen.queryByText("Ali")).toBeNull();
    focus(null);
    await tick(350);
    expect(host.read).toHaveBeenCalledTimes(2);
  });

  it("never reads an inactive editor or a line from another account or Space", async () => {
    show();
    focus({ viewId: "other-view" });
    await tick(350);
    focus({ account: "other-account" });
    await tick(350);
    focus({ spaceId: "other-space" });
    await tick(350);
    expect(host.read).not.toHaveBeenCalled();
    focus({});
    await tick(300);
    expect(screen.getByText("Ali")).toBeTruthy();
    act(() => {
      workspace().addSurface(workspaceSurfaceFromRoute("/spaces/alpha/terminal")!);
    });
    expect(screen.queryByText("Ali")).toBeNull();
    act(() => {
      workspace().focusView(current.viewId!);
    });
    act(() => switchSpaceWindow("beta"));
    await tick(300);
    expect(host.read).toHaveBeenCalledOnce();
  });

  it("does not ask native for an unsaved line and distinguishes a modified working tree", async () => {
    focus({ dirty: true });
    show();
    expect(screen.getByText("Unsaved changes")).toBeTruthy();
    await tick(300);
    expect(host.read).not.toHaveBeenCalled();
    host.read.mockResolvedValue({ kind: "modified" });
    focus({ dirty: false });
    await tick(300);
    expect(screen.getByText("Uncommitted changes")).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("shows no Git controls or file data without a native host", async () => {
    host.native = false;
    show();
    await tick(350);
    expect(host.read).not.toHaveBeenCalled();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("closes the comparison and fetches fresh attribution if the commit changed meanwhile", async () => {
    show();
    await tick(300);
    const newer = { ...commit, author: "Tess", oid: "98fe23531001" };
    host.read.mockResolvedValueOnce({ ...newer, change }).mockResolvedValue(newer);
    fireEvent.click(screen.getByRole("button", { name: /Git blame: Ali/ }));
    await tick(0);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByLabelText("Changes to notes.txt")).toBeNull();
    await tick(300);
    expect(screen.getByRole("button", { name: /Git blame: Tess/ })).toBeTruthy();
    expect(host.read).toHaveBeenLastCalledWith(expect.objectContaining({ details: false }));
  });

  it("reports a failed comparison without losing the commit or revealing a stale diff", async () => {
    show();
    await tick(300);
    host.read.mockRejectedValueOnce(new Error("access revoked"));
    fireEvent.click(screen.getByRole("button", { name: /Git blame: Ali/ }));
    await tick(0);
    expect(screen.getByText("Couldn’t read this change.")).toBeTruthy();
    expect(screen.getByText("Add notes")).toBeTruthy();
    expect(screen.queryByLabelText("Changes to notes.txt")).toBeNull();
  });
});
