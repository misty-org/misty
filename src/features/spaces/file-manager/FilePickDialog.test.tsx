import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry } from "@/features/files";
import { answer, resetNative } from "./tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("./tests/native")).invoke,
}));
vi.mock("@tauri-apps/api/webview", async () => (await import("./tests/native")).webview);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@/features/agents", () => import("./tests/agents"));
vi.mock("@/native/invoke", async () => ({ invoke: (await import("./tests/native")).invoke }));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tests/native")).webview.getCurrentWebview().listen,
}));
vi.mock("@/app/shell", () => ({
  useAppStore: (select: (state: unknown) => unknown) =>
    select({ app: { environment: { homeDir: "/Users/me" } } }),
}));

import { FilePickDialog, type FilePickChoice } from "./FilePickDialog";
import type { FileItem } from "./model";

const entry = (path: string, more: Partial<FileEntry> = {}): FileEntry => ({
  name: path.split("/").pop() ?? path,
  path,
  kind: "file",
  size: 10,
  modifiedMs: 1,
  createdMs: 0,
  hidden: false,
  ...more,
});

beforeEach(() => {
  resetNative();
  answer("files_grant_status", true);
  answer("files_places", { home: "/Users/me", drives: [] });
  answer("files_tags", []);
  answer("sources_tag_names", []);
  answer("op:files.starred", []);
  answer("sources_places", { sources: [], volumes: [], computers: [] });
  answer("files_index_status", { state: "off", files: 0 });
  answer("op:files.undo_state", {});
  answer("models_list", []);
  answer("op:files.recent", [entry("/Users/me/notes.txt"), entry("/Users/me/plan.pdf")]);
  answer("files_watch_open", (args: Record<string, unknown>) => ({
    id: `w${args.path}`,
    path: args.path,
    entries: [entry(`${args.path}/inner`, { kind: "folder" }), entry(`${args.path}/a.txt`)],
  }));
  answer("op:files.info", (input: Record<string, unknown>) => ({
    entry: entry(String(input.path)),
    kindLabel: "Text",
    parent: "/Users/me",
    permissions: "rw-r--r--",
    ownedByYou: true,
  }));
  answer("op:files.read_head", { text: "", truncated: false, binary: false });
});
afterEach(cleanup);

const open = (choice: FilePickChoice, more: Partial<Parameters<typeof FilePickDialog>[0]> = {}) => {
  const props = { onPick: vi.fn(), onPickFolder: vi.fn(), onCancel: vi.fn(), ...more };
  render(
    <TooltipProvider>
      <FilePickDialog choice={choice} {...props} />
    </TooltipProvider>,
  );
  return props;
};
const row = (name: string) => {
  const label = screen.getAllByText(name)[0];
  return (label.closest("[role='row']") ?? label) as HTMLElement;
};

describe("FilePickDialog", () => {
  it("shows only files it accepts and hands back the picked one", async () => {
    const onPick = vi.fn<(items: FileItem[]) => void>();
    open({ accept: ["text/plain"], multiple: true }, { onPick });
    await screen.findAllByText("notes.txt", undefined, { timeout: 5000 });
    expect(screen.queryByText("plan.pdf")).toBeNull();
    const pick = screen.getByRole("button", { name: "Open" });
    expect(pick.hasAttribute("disabled")).toBe(true);
    fireEvent.click(row("notes.txt"));
    await waitFor(() => expect(pick.hasAttribute("disabled")).toBe(false));
    fireEvent.click(pick);
    await waitFor(() => expect(onPick).toHaveBeenCalled());
    expect(onPick.mock.calls[0][0].map((item: { id: string }) => item.id)).toEqual([
      "/Users/me/notes.txt",
    ]);
  });

  it("says when what was picked couldn't open", async () => {
    open(
      { local: true },
      {
        onPick: vi.fn(async () => {
          throw new Error("too big");
        }),
      },
    );
    await screen.findAllByText("notes.txt");
    fireEvent.click(row("notes.txt"));
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    expect((await screen.findByRole("alert")).textContent).toBe("too big");
  });

  it("chooses the open folder, or the folder picked in it", async () => {
    const { onPickFolder, onCancel } = open({ folders: true });
    await screen.findAllByText("inner");
    expect(screen.queryByText("a.txt")).toBeNull();
    const choose = screen.getByRole("button", { name: "Choose" });
    await waitFor(() => expect(choose.hasAttribute("disabled")).toBe(false));
    const footer = choose.closest("[aria-label='Pick']") as HTMLElement;
    fireEvent.click(within(footer).getByRole("button", { name: "Cancel" }));
    fireEvent.click(choose);
    await waitFor(() => expect(onPickFolder).toHaveBeenCalledWith("/Users/me"));
    expect(onCancel).toHaveBeenCalled();
  });

  it("asks for access to the disk first", async () => {
    answer("files_grant_status", false);
    open({});
    expect(await screen.findByRole("button", { name: "Allow access" })).toBeTruthy();
  });
});
