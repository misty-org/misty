import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useWorkspaceDisk } from "./use_workspace_disk";
import { WorkspaceFileConflict } from "./WorkspaceFileConflict";
import {
  documentKey,
  discardFile,
  editFile,
  saveAllFiles,
  saveFile,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspace_drafts";

const local = vi.hoisted(() => ({
  invoke: vi.fn(),
  confirm: vi.fn(),
  dirty: vi.fn(),
  chatDirty: false,
  focused: true,
}));
vi.mock("@/native/invoke", () => ({ invoke: local.invoke }));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: local.confirm }));
vi.mock("@/features/app-windows", () => ({
  setWorkspaceFileDirty: local.dirty,
  useWorkspaceViewFocused: () => local.focused,
}));
vi.mock("@/features/agents/project_repository", () => ({
  isChatEditorDirty: () => local.chatDirty,
}));

const owner = {
  scope: "personal",
  workspaceId: "one",
  viewId: "view",
  root: "/work/tree",
  account: "alice",
};
const path = "src/demo.ts";
const onRead = vi.fn();
const draft = () => useWorkspaceDrafts.getState().drafts.get(documentKey(owner, path));
const writes = () => local.invoke.mock.calls.filter(([op]) => op === "project_write_file");
const button = (name: string) => screen.getByRole("button", { name });
const pending = new Map<string, (signal: "changed" | "cancelled") => void>();
let raw: string | null;
let revision: number;
let binary: boolean;

function Editor({ document = owner }: { document?: EditorOwner }) {
  const disk = useWorkspaceDisk(document, path, onRead);
  return (
    <>
      <WorkspaceFileConflict disk={disk} owner={document} path={path} />
      <output>{disk.draft?.text ?? disk.snapshot?.file.text}</output>
    </>
  );
}

const active = () => waitFor(() => expect(pending.size).toBe(1));
async function change(content: string | null) {
  await active();
  const [id, finish] = [...pending][0];
  pending.delete(id);
  raw = content;
  revision++;
  await act(async () => finish("changed"));
}

beforeEach(() => {
  vi.resetAllMocks();
  raw = "base";
  binary = false;
  revision = 1;
  local.chatDirty = false;
  local.focused = true;
  local.confirm.mockResolvedValue(true);
  local.invoke.mockImplementation(async (op, args) => {
    if (op === "project_workspace_dirty") return;
    if (op === "project_read_file") {
      if (raw == null) throw new Error("file unavailable");
      return {
        kind: binary ? "binary" : "text",
        text: binary ? null : raw,
        truncated: false,
        size: raw.length,
        mtimeMs: 1,
        revision: String(revision).repeat(64),
      };
    }
    if (op === "project_workspace_file_changed") {
      if (args.revision === null) {
        pending.get(args.watchId)?.("cancelled");
        pending.delete(args.watchId);
        return "cancelled";
      }
      return new Promise((resolve) => pending.set(args.watchId, resolve));
    }
    if (op === "project_write_file") {
      if (args.expected !== raw) throw new Error("Disk changed again.");
      raw = args.content;
      revision++;
      return;
    }
    throw new Error("Unexpected operation " + op);
  });
});

afterEach(() => {
  cleanup();
  pending.clear();
  if (draft()) discardFile(owner, path);
});

async function conflict(next = "other") {
  const view = render(<Editor />);
  await screen.findByText("base");
  act(() => editFile(owner, path, "base", "local\nedits"));
  await change(next);
  await screen.findByText(/This file changed on disk/);
  return view;
}
async function compare() {
  fireEvent.click(button("Compare"));
  return within(await screen.findByRole("dialog"));
}

it("reloads clean text, tears down the exact lease when hidden, and does not watch another account", async () => {
  const view = render(<Editor />);
  await active();
  expect(local.invoke).toHaveBeenCalledWith("project_workspace_file_changed", {
    account: owner.account,
    path: "/work/tree/src/demo.ts",
    workspaceRoot: owner.root,
    watchId: expect.any(String),
    revision: "1".repeat(64),
  });
  await change("new bytes");
  await screen.findByText("new bytes");
  await active();
  const [id] = [...pending.keys()];
  local.focused = false;
  view.rerender(<Editor />);
  expect(pending.size).toBe(0);
  expect(local.invoke).toHaveBeenCalledWith(
    "project_workspace_file_changed",
    expect.objectContaining({ account: owner.account, watchId: id, revision: null }),
  );
  local.focused = true;
  view.rerender(<Editor />);
  await active();
  view.rerender(<Editor key="other" document={{ ...owner, account: "bob", scope: "space" }} />);
  await active();
  expect(local.invoke).toHaveBeenLastCalledWith(
    "project_workspace_file_changed",
    expect.objectContaining({ account: "bob", revision: "2".repeat(64) }),
  );
  view.unmount();
  expect(pending.size).toBe(0);
  expect(writes()).toEqual([]);
  expect(local.dirty).not.toHaveBeenCalled();
});

it("holds a conflicting draft out of Save all and rebases only on explicit Keep", async () => {
  await conflict("disk\r\ntext");
  expect(draft()).toMatchObject({ text: "local\nedits", original: "base", external: true });
  expect(await saveAllFiles(owner)).toEqual([path]);
  fireEvent.click(button("Keep my edits"));
  await waitFor(() => expect(draft()?.original).toBe("disk\r\ntext"));
  expect(writes()).toEqual([]);
  await act(async () => {
    await saveAllFiles(owner);
  });
  expect(writes()).toEqual([
    [
      "project_write_file",
      {
        account: "alice",
        workspaceRoot: owner.root,
        path: "/work/tree/src/demo.ts",
        expected: "disk\r\ntext",
        content: "local\r\nedits",
      },
    ],
  ]);
  expect(draft()).toBeUndefined();
});

it("confirms reload and can undo it in this document without writing", async () => {
  await conflict();
  local.confirm.mockResolvedValueOnce(false);
  fireEvent.click(button("Reload from disk"));
  await waitFor(() => expect(button("Reload from disk").hasAttribute("disabled")).toBe(false));
  expect(draft()?.text).toBe("local\nedits");
  fireEvent.click(button("Reload from disk"));
  await screen.findByText("other");
  expect(draft()).toBeUndefined();
  fireEvent.click(button("Undo reload"));
  expect(draft()).toMatchObject({ text: "local\nedits", original: "other" });
  expect(writes()).toEqual([]);
});

it("invalidates an open comparison and checks the exact reviewed bytes before overwriting", async () => {
  await conflict();
  const modal = await compare();
  await change("newer");
  await modal.findByText(/comparison is out of date/);
  expect(modal.queryByRole("button", { name: "Overwrite disk" })).toBeNull();
  fireEvent.click(modal.getByRole("button", { name: "Compare again" }));
  const overwrite = await modal.findByRole("button", { name: "Overwrite disk" });
  local.confirm.mockResolvedValueOnce(false);
  fireEvent.click(overwrite);
  await waitFor(() => expect(overwrite.hasAttribute("disabled")).toBe(false));
  expect(writes()).toEqual([]);
  fireEvent.click(overwrite);
  await waitFor(() => expect(draft()).toBeUndefined());
  expect(writes()).toEqual([
    [
      "project_write_file",
      expect.objectContaining({
        path: "/work/tree/src/demo.ts",
        expected: "newer",
        content: "local\nedits",
      }),
    ],
  ]);
});

it("rejects a stale overwrite if disk changed without a watch event, and respects T3 drafts", async () => {
  await conflict();
  const modal = await compare();
  raw = "different";
  fireEvent.click(modal.getByRole("button", { name: "Overwrite disk" }));
  await modal.findByText(/comparison is out of date/);
  expect(writes()).toEqual([]);
  local.chatDirty = true;
  fireEvent.click(modal.getByRole("button", { name: "Compare again" }));
  fireEvent.click(await modal.findByRole("button", { name: "Overwrite disk" }));
  await waitFor(() => expect(draft()?.error).toMatch(/chat editor/));
  expect(writes()).toEqual([]);
  expect(draft()?.text).toBe("local\nedits");
});

it("stops watching on denied reads or binary replacements and retains unsaved content", async () => {
  await conflict();
  await change(null);
  await screen.findByText(/can’t be read/);
  expect(pending.size).toBe(0);
  expect(draft()?.text).toBe("local\nedits");
  await saveFile(owner, path);
  expect(writes()).toEqual([]);
  raw = "binary";
  binary = true;
  fireEvent.click(button("Check again"));
  await screen.findByText(/no longer be edited/);
  expect(pending.size).toBe(0);
  raw = "base";
  binary = false;
  fireEvent.click(button("Check again"));
  await active();
  expect(draft()?.external).toBe(false);
  expect(writes()).toEqual([]);
});

it("does not act on an old confirmation after leaving and returning to the same view", async () => {
  const view = await conflict();
  const modal = await compare();
  let resolve!: (result: boolean) => void;
  local.confirm.mockImplementationOnce(
    () =>
      new Promise<boolean>((finish) => {
        resolve = finish;
      }),
  );
  fireEvent.click(modal.getByRole("button", { name: "Overwrite disk" }));
  await waitFor(() => expect(local.confirm).toHaveBeenCalledOnce());
  local.focused = false;
  view.rerender(<Editor />);
  expect(screen.queryByRole("dialog")).toBeNull();
  local.focused = true;
  view.rerender(<Editor />);
  await act(async () => resolve(true));
  expect(writes()).toEqual([]);
  expect(draft()?.text).toBe("local\nedits");
});

it("does not apply a late reread after this view is hidden and shown again", async () => {
  const view = render(<Editor />);
  await active();
  let finish!: (file: unknown) => void;
  local.invoke.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  fireEvent.focus(window);
  await waitFor(() => expect(finish).toBeTypeOf("function"));
  local.focused = false;
  view.rerender(<Editor />);
  local.focused = true;
  view.rerender(<Editor />);
  await active();
  await act(async () =>
    finish({ kind: "text", text: "stale", truncated: false, revision: "5".repeat(64) }),
  );
  expect(screen.getByText("base")).toBeTruthy();
  expect(screen.queryByText("stale")).toBeNull();
});
