import { beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  invoke: vi.fn(async (_command: string, _args?: unknown) => {}),
}));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: native.invoke }));
vi.mock("@/shared/platform/tauri", () => ({
  safeTauriAssetUrl: (path: string, protocol?: string) => `${protocol ?? "asset"}://${path}`,
}));

import { disk, fileUrl } from "./disk";

beforeEach(() => native.invoke.mockClear());

describe("disk", () => {
  it("sends each native command with its arguments", async () => {
    const commands: [Promise<unknown>, string, Record<string, unknown> | undefined][] = [
      [disk.readBytes("/a"), "files_read_bytes", { path: "/a" }],
      [
        disk.giveFolder({ agentId: "a", path: "/p" }),
        "agent_file_grant_create",
        { request: { agentId: "a", path: "/p" } },
      ],
      [disk.folderGrants(), "agent_file_grants_list", { agentId: null }],
      [disk.folderGrants("a"), "agent_file_grants_list", { agentId: "a" }],
      [disk.removeFolderGrant("g"), "agent_file_grant_revoke", { id: "g" }],
      [disk.versions("/a"), "files_versions", { path: "/a" }],
      [disk.restoreVersion("/a", 2), "files_version_restore", { path: "/a", id: 2 }],
      [disk.versionCopy("/a", 2), "files_version_copy", { path: "/a", id: 2 }],
      [disk.setVersionsLimit(null), "files_set_versions_limit", { bytes: null }],
      [disk.agentDeleteOn(), "files_agent_delete_status", undefined],
      [disk.allowAgentDelete(), "files_agent_delete_allow", undefined],
      [disk.stopAgentDelete(), "files_agent_delete_stop", undefined],
    ];
    await Promise.all(commands.map(([call]) => call));
    commands.forEach(([, command, args], index) =>
      expect(native.invoke.mock.calls[index]).toEqual(args ? [command, args] : [command]),
    );
  });

  it("addresses a file on this computer through Misty's own protocol", () => {
    expect(fileUrl("/a.png", 7)).toBe("misty-disk:///a.png?kind=file&v=7");
  });
});
