import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Source } from "@/features/file-access";
import { answer, emit, flush, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
vi.mock(
  "@tauri-apps/api/webview",
  async () => (await import("@/features/file-manager/tests/native")).webview,
);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@/native/invoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("@/features/file-manager/tests/native")).webview.getCurrentWebview().listen,
}));
vi.mock("@/shared/platform/open_external_link", () => ({
  openExternalLink: vi.fn(async () => undefined),
  openSystemExternalLink: vi.fn(async () => undefined),
}));

import { thumbnailFor } from "@/features/file-manager/views/FileItems";
import { leftOutLine, useLeftOutStore } from "@/features/file-manager/views/left_out";
import { diskItem, sourceItem } from "@/features/file-manager/model";
import { forgetFailedSignIn, startSignIn } from "@/features/file-manager/settings/sign_ins";
import {
  entry,
  openHome,
  page,
  readyFiles,
  row,
} from "@/features/file-manager/tests/FilesPageSetup";

const cloud = (id: string, service: string, name: string): Source => ({
  id,
  kind: "cloud_drive",
  name,
  origin: { type: "cloud", service, account: "", root: "", options: {} },
  contents: false,
  availability: "live",
  createdAt: 0,
  indexedAt: null,
  records: 0,
  bytes: 0,
});
const items = () => screen.getByRole("group", { name: "Items" });
const tool = (name: string) => screen.getAllByRole("button", { name })[0];

beforeEach(() => {
  readyFiles();
  forgetFailedSignIn();
  useLeftOutStore.setState({ bySource: {} });
});
afterEach(cleanup);

describe("a sign-in started from Files", () => {
  it("opens again on what was filled in, saying what went wrong", async () => {
    answer("sources_cloud_sign_in", "https://accounts.example/sign-in");
    await openHome();
    const signIn = { service: "dropbox", name: "Work", root: "", contents: false } as const;
    await act(() => startSignIn(signIn, "files"));
    act(() => emit("sources://sign-in-failed", { service: "gdrive", error: "Another one." }));
    expect(screen.queryByText("Another one.")).toBeNull();
    act(() =>
      emit("sources://sign-in-failed", { service: "dropbox", error: "Access was denied." }),
    );
    expect(await screen.findByText("Access was denied.")).toBeTruthy();
    expect(screen.getByDisplayValue("Work")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByText("Access was denied.")).toBeNull());
  });

  it("leaves one started in Settings to Settings", async () => {
    answer("sources_cloud_sign_in", "https://accounts.example/sign-in");
    await openHome();
    const signIn = { service: "dropbox", name: "Work", root: "", contents: false } as const;
    await act(() => startSignIn(signIn, "settings"));
    act(() =>
      emit("sources://sign-in-failed", { service: "dropbox", error: "Access was denied." }),
    );
    await flush();
    expect(screen.queryByText("Access was denied.")).toBeNull();
  });
});

describe("a Trash macOS keeps closed to Misty", () => {
  const notice = "Misty can't take items back out of the Trash";

  it("offers no undo that can't work, and says where trashed items come back", async () => {
    answer("files_grant_status", "system");
    answer("op:files.undo_state", { undo: "Undo Move to Trash" });
    answer("op:files.trashed", []);
    await openHome();
    await waitFor(() => expect(sent("op:files.undo_state").length).toBeGreaterThan(0));
    await flush();
    expect(screen.queryByRole("button", { name: "Undo Move to Trash" })).toBeNull();
    expect(tool("Undo").hasAttribute("disabled")).toBe(true);
    fireEvent.click(tool("Trash"));
    expect(await screen.findByText("macOS keeps the Trash closed")).toBeTruthy();
    fireEvent.click(tool("Open Full Disk Access"));
    expect(sent("files_full_disk_settings")).toHaveLength(1);
  });

  it("says so before the first trashing, and never again once the person goes on", async () => {
    answer("files_grant_status", "system");
    answer("op:files.trash", []);
    await openHome();
    const trash = async () => {
      fireEvent.click(row("todo.txt"));
      await waitFor(() => expect(tool("Move to Trash").hasAttribute("disabled")).toBe(false));
      fireEvent.click(tool("Move to Trash"));
    };
    await trash();
    await screen.findByText(notice);
    fireEvent.click(screen.getByRole("button", { name: "Open Full Disk Access" }));
    await waitFor(() => expect(screen.queryByText(notice)).toBeNull());
    expect(sent("files_full_disk_settings")).toHaveLength(1);
    expect(sent("op:files.trash")).toEqual([]);

    await trash();
    await screen.findByText(notice);
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    await waitFor(() => expect(sent("op:files.trash")).toHaveLength(1));
    await waitFor(() => expect(screen.queryByText(notice)).toBeNull());

    await trash();
    await waitFor(() => expect(sent("op:files.trash")).toHaveLength(2));
    expect(screen.queryByText(notice)).toBeNull();
  });
});

describe("a storage place", () => {
  it("says Delete where the storage keeps no trash, and names the trash where it does", async () => {
    answer("sources_places", {
      sources: [cloud("b", "s3", "Bucket"), cloud("g", "gdrive", "Drive files")],
      volumes: [],
    });
    answer("sources_list_dir", [
      { path: "a.txt", name: "a.txt", folder: false, size: 1, modified: 1 },
    ]);
    page();
    fireEvent.click(await screen.findByRole("button", { name: /^Bucket/ }));
    await within(items()).findByText("a.txt");
    expect(tool("Delete")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Move to Trash" })).toBeNull();
    fireEvent.contextMenu(row("a.txt"));
    expect(await screen.findByRole("menuitem", { name: /^Delete/ })).toBeTruthy();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    fireEvent.click(await screen.findByRole("button", { name: /^Drive files/ }));
    await waitFor(() => expect(tool("Move to Google Drive trash")).toBeTruthy());
  });

  it("says which folders a listing left out, with a way to look again", async () => {
    answer("sources_places", { sources: [cloud("g", "gdrive", "Drive files")], volumes: [] });
    answer("sources_rescan", null);
    answer("jobs_list", [
      {
        id: "2",
        kind: "sources.list",
        label: "Listing Drive files",
        status: "completed",
        output: {
          source: "g",
          listed: 3,
          leftOut: [{ path: "Work/Plans", why: "same-name" }],
        },
      },
      {
        id: "1",
        kind: "sources.list",
        label: "Listing Drive files",
        status: "completed",
        output: { source: "g", listed: 3, leftOut: [{ path: "Older", why: "closed" }] },
      },
    ]);
    page();
    expect(await screen.findByText("Partly listed")).toBeTruthy();
    fireEvent.keyDown(screen.getByRole("button", { name: "Actions for Drive files" }), {
      key: "Enter",
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: /Show folders not listed/ }));
    expect(await screen.findByText("Plans")).toBeTruthy();
    expect(screen.queryByText("Older")).toBeNull();
    expect(screen.getByText("Rename one of the items that share a name.")).toBeTruthy();
    expect(screen.getByText("Two items there share a name, in Work")).toBeTruthy();
    expect(screen.queryByText(/this account can open/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Look again" }));
    await waitFor(() => expect(sent("sources_rescan")).toEqual([{ id: "g" }]));
    act(() =>
      emit("jobs://event", {
        kind: "sources.list",
        label: "Listing Drive files",
        status: "completed",
        output: { source: "g", listed: 4, leftOut: [] },
      }),
    );
    await waitFor(() => expect(screen.queryByText("Partly listed")).toBeNull());
  });
});

describe("two places with one name", () => {
  it("say only what their own listing left out", async () => {
    answer("sources_places", {
      sources: [cloud("a", "s3", "Bucket"), cloud("b", "s3", "Bucket")],
      volumes: [],
    });
    answer("jobs_list", [
      {
        id: "1",
        kind: "sources.list",
        label: "Listing Bucket",
        status: "completed",
        output: { source: "b", listed: 3, leftOut: [{ path: "Shut", why: "closed" }] },
      },
    ]);
    page();
    await waitFor(() => expect(screen.getAllByText("Partly listed")).toHaveLength(1));
    expect(leftOutLine(useLeftOutStore.getState().bySource.b)).toBe(
      "Not listed: Shut. Check that this account can open them.",
    );
    expect(useLeftOutStore.getState().bySource.a).toBeUndefined();
  });
});

describe("a drive that comes or goes", () => {
  it("shows in the sidebar as soon as the system says so", async () => {
    await openHome();
    const before = sent("files_places").length;
    act(() => emit("files://drives", null));
    await waitFor(() => expect(sent("files_places").length).toBe(before + 1));
  });
});

describe("a file that is only online", () => {
  it("is marked, and read only when the person asks", async () => {
    answer("files_watch_open", (args: Record<string, unknown>) => ({
      id: `w${args.path}`,
      path: args.path,
      entries: [entry("/Users/me/todo.txt", { onlineOnly: true })],
    }));
    await openHome();
    expect(within(items()).getByRole("img", { name: "Only online" })).toBeTruthy();
    fireEvent.click(row("todo.txt"));
    const download = await screen.findByRole("button", { name: "Download and preview" });
    expect(sent("op:files.read_head")).toEqual([]);
    expect(sent("op:files.media")).toEqual([]);
    fireEvent.click(download);
    await waitFor(() => expect(sent("op:files.read_head")).toHaveLength(1));
  });

  it("draws no picture of its own", () => {
    const stat = { path: "p.png", name: "p.png", folder: false, size: 1, modified: 1 };
    expect(thumbnailFor(sourceItem("s", stat, true))).toBeTruthy();
    expect(thumbnailFor(sourceItem("s", { ...stat, onlineOnly: true }, true))).toBeUndefined();
    expect(thumbnailFor(diskItem(entry("/p.png")))).toBeTruthy();
    expect(thumbnailFor(diskItem(entry("/p.png", { onlineOnly: true })))).toBeUndefined();
  });
});
