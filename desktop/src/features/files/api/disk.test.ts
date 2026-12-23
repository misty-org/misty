import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  answer,
  emit,
  flush,
  invoke,
  refuse,
  resetNative,
  sent,
} from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
vi.mock(
  "@tauri-apps/api/webview",
  async () => (await import("@/features/file-manager/tests/native")).webview,
);
const tauri = vi.hoisted(() => ({ on: true }));
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => tauri.on,
  safeTauriAssetUrl: (path: string, protocol?: string) => `${protocol ?? "asset"}://${path}`,
}));

import {
  disk,
  fileEvents,
  fileUrl,
  frameUrl,
  needsConfirm,
  onFilesEvent,
  sourceFileUrl,
  sourceThumbnailUrl,
  thumbnailUrl,
} from "./disk";
import { albumsAPI } from "./albums";
import { sourcesAPI } from "./sources";

beforeEach(() => {
  resetNative();
  tauri.on = true;
});
afterEach(() => vi.useRealTimers());

const plan = { moves: [] } as never;
const rule = { kind: "add", text: "x", at: "after" } as const;

describe("disk", () => {
  const folder = {
    agentId: "a",
    path: "/p",
    allowed: "read" as const,
    computer: null,
    computerName: null,
  };
  it("sends each native command with its arguments", async () => {
    const commands: [Promise<unknown>, string, Record<string, unknown>][] = [
      [disk.granted(), "files_grant_status", {}],
      [disk.grant(), "files_grant", {}],
      [disk.revokeGrant(), "files_grant_revoke", {}],
      [disk.openFullDiskSettings(), "files_full_disk_settings", {}],
      [disk.places(), "files_places", {}],
      [disk.watchOpen("/a", true), "files_watch_open", { path: "/a", hidden: true }],
      [disk.watchClose("w"), "files_watch_close", { id: "w" }],
      [disk.readBytes("/a"), "files_read_bytes", { path: "/a" }],
      [
        disk.transfer("copy", ["/a"], "/b", { "/a": "skip" }, "op"),
        "files_transfer",
        { op: "copy", sources: ["/a"], dir: "/b", resolutions: { "/a": "skip" }, opId: "op" },
      ],
      [disk.cancel("op"), "files_cancel", { opId: "op" }],
      [disk.jobs(), "jobs_list", {}],
      [disk.pauseJob("j"), "jobs_pause", { id: "j" }],
      [disk.resumeJob("j"), "jobs_resume", { id: "j" }],
      [disk.cancelJob("j"), "jobs_cancel", { id: "j" }],
      [disk.clearFinishedJobs(), "jobs_clear_finished", {}],
      [
        disk.giveFolder({ agentId: "a", path: "/p" }),
        "agent_file_grant_create",
        { request: { agentId: "a", path: "/p" } },
      ],
      [disk.folderGrants(), "agent_file_grants_list", { agentId: null }],
      [disk.folderGrants("a"), "agent_file_grants_list", { agentId: "a" }],
      [disk.removeFolderGrant("g"), "agent_file_grant_revoke", { id: "g" }],
      [disk.folderAccess(), "agent_folder_access_list", { agentId: null }],
      [
        disk.setFolderAccess(folder, "ask"),
        "agent_folder_access_set",
        { agentId: "a", path: "/p", allowed: "ask" },
      ],
      [
        disk.removeFolderAccess(folder),
        "agent_folder_access_remove",
        { agentId: "a", path: "/p", computer: null },
      ],
      [disk.answerFolderQuestion("q", "once"), "agent_folder_answer", { id: "q", said: "once" }],
      [disk.agentChanges("/p"), "files_agent_changes", { path: "/p" }],
      [disk.undoAgentChange("/p", "h"), "files_agent_change_undo", { path: "/p", replaced: "h" }],
      [disk.copyToClipboard(["/a"], true), "files_clipboard_set", { paths: ["/a"], cut: true }],
      [disk.clipboard(), "files_clipboard", {}],
      [disk.open(["/a"]), "files_open", { paths: ["/a"], confirmed: false }],
      [disk.appsFor("/a"), "files_apps_for", { path: "/a" }],
      [
        disk.openWith("/a", "App", true),
        "files_open_with",
        { path: "/a", app: "App", confirmed: true },
      ],
      [disk.reveal("/a"), "files_reveal", { path: "/a" }],
      [disk.openTerminal("/a"), "files_open_terminal", { path: "/a" }],
      [disk.tags(), "files_tags", {}],
      [
        disk.search("q", "/a", 10),
        "files_search",
        { query: "q", scope: "/a", limit: 10, narrow: null },
      ],
      [disk.indexStatus(), "files_index_status", {}],
      [disk.eject("/v"), "files_eject", { path: "/v" }],
      [disk.share(["/a"], 1, 2), "files_share", { paths: ["/a"], x: 1, y: 2 }],
      [disk.dragOut(["/a"]), "files_drag_out", { paths: ["/a"] }],
      [disk.versions("/a"), "files_versions", { path: "/a" }],
      [disk.restoreVersion("/a", 3), "files_version_restore", { path: "/a", id: 3 }],
      [disk.versionCopy("/a", 3), "files_version_copy", { path: "/a", id: 3 }],
      [disk.backupSettings(), "files_backup_settings", {}],
      [
        disk.setBackupSettings({ folder: "/b", daily: true, versions: false, lastAt: null }),
        "files_set_backup_settings",
        { settings: { folder: "/b", daily: true, versions: false, lastAt: null } },
      ],
      [disk.backUpNow(), "files_back_up_now", {}],
      [disk.restoreBackup("/b"), "files_restore_backup", { path: "/b" }],
      [
        disk.exportArchive({ kind: "disk", path: "/a" }, "/out", "op"),
        "files_export",
        { from: { kind: "disk", path: "/a" }, to: "/out", opId: "op" },
      ],
      [disk.setVersionsLimit(null), "files_set_versions_limit", { bytes: null }],
      [disk.changeTag("Red", null), "files_tag_change", { name: "Red", to: null }],
      [
        disk.arrange(plan, "Organize", "/a", "op"),
        "files_arrange",
        { plan, title: "Organize", dir: "/a", opId: "op" },
      ],
      [disk.agentDeleteOn(), "files_agent_delete_status", {}],
      [disk.allowAgentDelete(), "files_agent_delete_allow", {}],
      [disk.stopAgentDelete(), "files_agent_delete_stop", {}],
    ];
    await Promise.all(commands.map(([done]) => done));
    for (const [, command, args] of commands) expect(sent(command), command).toContainEqual(args);
  });

  it("sends file operations by name with their input and operation id", async () => {
    const ops: [Promise<unknown>, string, Record<string, unknown>][] = [
      [disk.list("/a", false), "files.list", { path: "/a", hidden: false }],
      [disk.info("/a"), "files.info", { path: "/a" }],
      [disk.folderSize("/a", "op"), "files.folder_size", { path: "/a" }],
      [disk.freeSpace("/a"), "files.free_space", { path: "/a" }],
      [disk.readHead("/a", 9), "files.read_head", { path: "/a", limit: 9 }],
      [disk.createFolder("/a", "n"), "files.create_folder", { dir: "/a", name: "n" }],
      [disk.createFile("/a", "n"), "files.create_file", { dir: "/a", name: "n" }],
      [disk.rename("/a", "n"), "files.rename", { path: "/a", name: "n" }],
      [disk.duplicate(["/a"]), "files.duplicate", { paths: ["/a"] }],
      [disk.conflicts(["/a"], "/b"), "files.conflicts", { sources: ["/a"], dir: "/b" }],
      [disk.trash(["/a"]), "files.trash", { paths: ["/a"] }],
      [disk.trashed(), "files.trashed", {}],
      [disk.putBack(["t"]), "files.put_back", { ids: ["t"] }],
      [disk.deleteNow(["/a"], "op"), "files.delete_now", { paths: ["/a"] }],
      [disk.deleteTrashed(["t"]), "files.delete_trashed", { ids: ["t"] }],
      [disk.undoState(), "files.undo_state", {}],
      [disk.undo(), "files.undo", {}],
      [disk.redo(), "files.redo", {}],
      [disk.starred(), "files.starred", {}],
      [disk.star(["/a"], true), "files.star", { paths: ["/a"], on: true }],
      [disk.recent(), "files.recent", {}],
      [disk.noteRecent("/a"), "files.note_recent", { path: "/a" }],
      [disk.setTags(["/a"], []), "files.set_tags", { paths: ["/a"], tags: [] }],
      [disk.tagged("Red"), "files.tagged", { name: "Red" }],
      [disk.compress(["/a"]), "files.compress", { paths: ["/a"] }],
      [disk.extract("/a.zip", "op"), "files.extract", { path: "/a.zip" }],
      [disk.checksum("/a"), "files.checksum", { path: "/a" }],
      [disk.media("/a"), "files.media", { path: "/a" }],
      [disk.speedTest("/v", "op"), "files.speed_test", { path: "/v" }],
      [disk.collection("videos"), "files.collection", { kind: "videos" }],
      [disk.sizeTree("/a", "op"), "files.size_tree", { path: "/a" }],
      [
        disk.organizePlan("/a", "kind" as never, "month" as never),
        "files.organize_plan",
        { dir: "/a", by: "kind", period: "month" },
      ],
      [disk.flattenPlan("/a"), "files.flatten_plan", { dir: "/a" }],
      [
        disk.mergePlan("/a", "/b", "skip"),
        "files.merge_plan",
        { from: "/a", into: "/b", policy: "skip" },
      ],
      [
        disk.setAttributes("/a", { hidden: true }),
        "files.set_attributes",
        { path: "/a", hidden: true },
      ],
      [disk.makeLink("/a"), "files.make_link", { path: "/a" }],
      [disk.renamePreview(["/a"], rule), "files.rename_preview", { paths: ["/a"], rule }],
      [disk.renameMany(["/a"], rule), "files.rename_many", { paths: ["/a"], rule }],
      [disk.duplicates("/a", "op"), "files.duplicates", { dir: "/a" }],
      [disk.compare("/a", "/b", "op"), "files.compare", { left: "/a", right: "/b" }],
    ];
    await Promise.all(ops.map(([done]) => done));
    for (const [, name, input] of ops) expect(sent(`op:${name}`), name).toContainEqual(input);
    expect(invoke).toHaveBeenCalledWith("files_op", {
      name: "files.folder_size",
      input: { path: "/a" },
      opId: "op",
    });
    expect(invoke).toHaveBeenCalledWith("files_op", {
      name: "files.info",
      input: { path: "/a" },
      opId: null,
    });
  });

  it("hands back what the native side answers", async () => {
    answer("op:files.list", { path: "/a", entries: [] });
    answer("op:files.star", null);
    await expect(disk.list("/a", false)).resolves.toEqual({ path: "/a", entries: [] });
    await expect(disk.star(["/a"], false)).resolves.toBeUndefined();
  });

  it("builds addresses for files, thumbnails and frames", () => {
    expect(thumbnailUrl("/a.png", 7, 128)).toBe("misty-disk:///a.png?kind=thumbnail&size=128&v=7");
    expect(fileUrl("/a.png", 7)).toBe("misty-disk:///a.png?kind=file&v=7");
    expect(frameUrl("/a.mov", 2, 7, 64)).toBe("misty-disk:///a.mov?kind=frame&n=2&size=64&v=7");
    expect(sourceThumbnailUrl("s", "x/y.png", "e1", 64)).toBe(
      "misty-disk:///x/y.png?kind=thumbnail&size=64&v=e1&source=s",
    );
    expect(sourceFileUrl("s", "x/y.png", "e1")).toBe(
      "misty-disk:///x/y.png?kind=file&v=e1&source=s",
    );
  });

  it("reads when a command needs the person's OK first", () => {
    expect(needsConfirm(new Error("needs-confirm: Script.app"))).toBe("Script.app");
    expect(needsConfirm("needs-confirm:")).toBe("file");
    expect(needsConfirm(new Error("nope"))).toBeNull();
    expect(needsConfirm(42)).toBeNull();
  });
});

describe("file events", () => {
  it("passes events to a listener until it stops", async () => {
    const heard: unknown[] = [];
    const stop = onFilesEvent(fileEvents.index, (payload) => heard.push(payload));
    await flush();
    emit(fileEvents.index, { state: "ready" });
    stop();
    emit(fileEvents.index, { state: "off" });
    expect(heard).toEqual([{ state: "ready" }]);
  });

  it("drops a listener stopped before it was set up", async () => {
    const heard: unknown[] = [];
    const stop = onFilesEvent(fileEvents.index, (payload) => heard.push(payload));
    stop();
    await flush();
    emit(fileEvents.index, "x");
    expect(heard).toEqual([]);
  });

  it("listens to nothing outside the app", () => {
    tauri.on = false;
    const stop = onFilesEvent(fileEvents.folder, () => undefined);
    expect(stop).toBeTypeOf("function");
    stop();
  });
});

describe("sources and albums", () => {
  it("sends each places command with its arguments", async () => {
    const commands: [Promise<unknown>, string, Record<string, unknown>][] = [
      [sourcesAPI.places(), "sources_places", {}],
      [sourcesAPI.addFolder("/a", true), "sources_add_folder", { path: "/a", contents: true }],
      [
        sourcesAPI.addCloud({ service: "s3", name: "B" }),
        "sources_add_cloud",
        { request: { service: "s3", name: "B" } },
      ],
      [
        sourcesAPI.cloudSignIn({ service: "gdrive", name: "D" }),
        "sources_cloud_sign_in",
        { request: { service: "gdrive", name: "D" } },
      ],
      [sourcesAPI.sftpServerKey("h:22"), "sources_sftp_server_key", { endpoint: "h:22" }],
      [sourcesAPI.sftpTrust("h", 22, "k"), "sources_sftp_trust", { host: "h", port: 22, key: "k" }],
      [sourcesAPI.remove("s"), "sources_remove", { id: "s" }],
      [sourcesAPI.rescan("s"), "sources_rescan", { id: "s" }],
      [
        sourcesAPI.set("s", { versions: true }),
        "sources_set",
        { id: "s", contents: null, name: null, versions: true },
      ],
      [sourcesAPI.listDir("s", "p"), "sources_list_dir", { id: "s", path: "p" }],
      [
        sourcesAPI.read("s", "p", 0, 10),
        "sources_read",
        { id: "s", path: "p", offset: 0, length: 10 },
      ],
      [sourcesAPI.openCopy("s", "p"), "sources_open_copy", { id: "s", path: "p" }],
      [
        sourcesAPI.create("s", "f", "n", "file"),
        "sources_create",
        { id: "s", folder: "f", name: "n", kind: "file" },
      ],
      [
        sourcesAPI.rename("s", { path: "p", folder: true }, "n"),
        "sources_rename",
        { id: "s", path: "p", name: "n", folder: true },
      ],
      [
        sourcesAPI.transfer({ direction: "download", source: "s", paths: [], dir: "/d" }, "op"),
        "sources_transfer",
        { direction: { direction: "download", source: "s", paths: [], dir: "/d" }, opId: "op" },
      ],
      [sourcesAPI.media("s", "p"), "sources_media", { id: "s", path: "p" }],
      [sourcesAPI.byDate("s"), "sources_by_date", { id: "s" }],
      [sourcesAPI.setTags("s", ["p"], []), "sources_set_tags", { id: "s", paths: ["p"], tags: [] }],
      [sourcesAPI.tagged("Red"), "sources_tagged", { name: "Red" }],
      [sourcesAPI.tagNames(), "sources_tag_names", {}],
      [sourcesAPI.syncRules(), "sources_sync_rules", {}],
      [
        sourcesAPI.syncAdd("a", "p", "b", "q"),
        "sources_sync_add",
        { from: "a", fromPath: "p", to: "b", toPath: "q" },
      ],
      [sourcesAPI.syncRun("r"), "sources_sync_run", { id: "r" }],
      [sourcesAPI.syncRemove("r"), "sources_sync_remove", { id: "r" }],
      [
        sourcesAPI.trashDuplicates({ source: "a", path: "p" }, []),
        "sources_trash_duplicates",
        { keep: { source: "a", path: "p" }, remove: [] },
      ],
      [sourcesAPI.copies(), "sources_copies", { id: null }],
      [sourcesAPI.duplicates(), "sources_duplicates", {}],
      [sourcesAPI.copiesOf("p"), "sources_copies_of", { id: null, path: "p" }],
      [sourcesAPI.sizeTree("s", "p"), "sources_size_tree", { id: "s", path: "p" }],
      [
        sourcesAPI.trash("s", [{ path: "p", folder: false }]),
        "sources_trash",
        { id: "s", items: [{ path: "p", folder: false }] },
      ],
      [
        sourcesAPI.search("q", { source: "s" }),
        "sources_search",
        { query: "q", folder: null, source: "s", path: null, limit: 50 },
      ],
      [albumsAPI.list(), "albums_list", {}],
      [albumsAPI.create("A"), "albums_create", { name: "A" }],
      [albumsAPI.rename("1", "B"), "albums_rename", { id: "1", name: "B" }],
      [albumsAPI.remove("1"), "albums_delete", { id: "1" }],
      [albumsAPI.add("1", []), "albums_add", { id: "1", items: [] }],
      [albumsAPI.take("1", []), "albums_remove", { id: "1", items: [] }],
      [albumsAPI.items("1"), "albums_items", { id: "1" }],
      [albumsAPI.located(), "photos_on_map", {}],
    ];
    await Promise.all(commands.map(([done]) => done));
    for (const [, command, args] of commands) expect(sent(command), command).toContainEqual(args);
  });
});

describe("deleting for good", () => {
  it("reads a no in the system's own question as a cancel, and nothing else as one", async () => {
    refuse("sources_trash", "Nothing was deleted.");
    refuse("sources_trash_duplicates", "Nothing was deleted.");
    const cancelled = { failed: [], cancelled: true };
    expect(await sourcesAPI.trash("s", [{ path: "p", folder: false }])).toEqual(cancelled);
    expect(await sourcesAPI.trashDuplicates({ source: "a", path: "p" }, [])).toEqual(cancelled);
    refuse("sources_trash", "It's offline.");
    await expect(sourcesAPI.trash("s", [{ path: "p", folder: false }])).rejects.toThrow(
      "It's offline.",
    );
  });

  it("says what failed and whether it was stopped", async () => {
    const failed = [{ path: "/a", error: "busy" }];
    answer("op:files.delete_now", { failed, cancelled: false });
    expect(await disk.deleteNow(["/a"], "op")).toEqual({ failed, cancelled: false });
    answer("op:files.delete_now", { failed: [], cancelled: true });
    expect(await disk.deleteNow(["/a"], "op")).toEqual({ failed: [], cancelled: true });
  });
});
