import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));
vi.mock("../../personal/agent_account", () => ({ agentAccountId: () => "acct" }));
vi.mock("@/shared/platform/tauri", () => ({
  safeTauriAssetUrl: (path: string, scheme: string) => `${scheme}://${path}`,
}));

import { filesApi, imageFileUrl } from "./files_api";

beforeEach(() => invoke.mockReset().mockResolvedValue(undefined));

describe("filesApi", () => {
  it("asks the native side for each file operation under the person's account", async () => {
    const cases: [() => unknown, string, Record<string, unknown> | undefined][] = [
      [() => filesApi.listDir("/p", "/root"), "project_list_dir", { path: "/p", gitIgnoreRoot: "/root" }],
      [() => filesApi.readFile("/f"), "project_read_file", { path: "/f" }],
      [() => filesApi.readBytes("/f"), "project_read_bytes", { path: "/f" }],
      [() => filesApi.writeFile("/f", "x"), "project_write_file", { path: "/f", content: "x" }],
      [() => filesApi.createDir("/d"), "project_create_dir", { path: "/d" }],
      [() => filesApi.createFile("/f"), "project_create_file", { path: "/f" }],
      [() => filesApi.rename("/a", "/b"), "project_rename", { from: "/a", to: "/b" }],
      [() => filesApi.trash("/f"), "project_trash", { path: "/f" }],
      [() => filesApi.duplicate("/f"), "project_duplicate", { path: "/f" }],
      [() => filesApi.paste("/s", "/t"), "project_paste", { source: "/s", targetDir: "/t" }],
      [() => filesApi.pasteClipboard("/t"), "project_paste_clipboard", { targetDir: "/t" }],
      [() => filesApi.clipboardSetFiles(["/a"]), "project_clipboard_set_files", { paths: ["/a"] }],
      [() => filesApi.searchText("/p", "q"), "project_search_text", { path: "/p", query: "q" }],
      [() => filesApi.fileIndex("/p"), "project_file_index", { path: "/p" }],
      [() => filesApi.htmlPreview("/p"), "project_html_preview_open", { path: "/p" }],
      [() => filesApi.gitTreeStatus([]), "project_git_tree_status", { levels: [] }],
      [() => filesApi.reveal("/p"), "project_reveal", { path: "/p" }],
      [() => filesApi.openInBrowser("/p"), "project_open_in_browser", { path: "/p" }],
    ];
    for (const [call, command, args] of cases) {
      invoke.mockClear();
      await call();
      expect(invoke).toHaveBeenCalledWith(command, { account: "acct", ...args });
    }
  });

  it("reads the clipboard without an account", async () => {
    await filesApi.clipboardSnapshot();
    expect(invoke).toHaveBeenCalledWith("project_clipboard_snapshot");
    await filesApi.clipboardChangeCount();
    expect(invoke).toHaveBeenCalledWith("project_clipboard_change_count");
  });

  it("builds a picture's address with its account and version", () => {
    expect(imageFileUrl("/a.png")).toBe("misty-file:///a.png?account=acct");
    expect(imageFileUrl("/a.png", 3)).toBe("misty-file:///a.png?account=acct&v=3");
  });
});
