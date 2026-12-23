import { it, vi, expect } from "vitest";
import { pickWorkspaceFolder, readWorkspaceFolder } from "./workspace_folder";
const host = vi.hoisted(() => ({ account: "alice", invoke: vi.fn(), selectFolder: vi.fn() }));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/lib/file_pick", () => ({ pickPaths: host.selectFolder }));
it("asks the host only for the exact selected folder, and never inherits a parent repo", async () => {
  host.selectFolder.mockResolvedValueOnce(["/repo/info.guide"]);
  host.invoke
    .mockRejectedValueOnce("That path isn't in a linked folder.")
    .mockResolvedValueOnce("/repo");
  await expect(pickWorkspaceFolder(host.account, "alpha", () => true)).rejects.toThrow(
    "link only this folder",
  );
  expect(host.invoke.mock.calls.map((c) => c[0])).not.toContain("space_folder_grant");
  host.invoke.mockResolvedValueOnce({ repo_root: "/repo", bare: false });
  expect(await readWorkspaceFolder(host.account, "/repo/sub")).toEqual({
    path: "/repo/sub",
    git: null,
  });
  await expect(readWorkspaceFolder(host.account, "/repo/../other")).rejects.toThrow(
    "Choose a folder",
  );
  host.selectFolder.mockResolvedValueOnce(["/approved"]);
  host.invoke
    .mockRejectedValueOnce("That path isn't in a linked folder.")
    .mockResolvedValueOnce("/approved")
    .mockResolvedValueOnce("/approved")
    .mockResolvedValueOnce(null);
  expect(await pickWorkspaceFolder(host.account, "alpha", () => true)).toEqual({
    path: "/approved",
    git: null,
  });
  expect(host.invoke).toHaveBeenCalledWith("space_folder_grant", {
    account: host.account,
    space: "alpha",
    path: "/approved",
  });
});
