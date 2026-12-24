import { describe, expect, it } from "vitest";
import type { MemoryFileRecord } from "./memory_file_types";
import { buildMemoryTree, findNodePathByFileId, needsOriginCheck } from "./memory_tree";

function makeFile(overrides: Partial<MemoryFileRecord>): MemoryFileRecord {
  return {
    id: "mf_1",
    server_id: "srv_1",
    space_id: "sp_eng",
    owner_user_id: "u_me",
    path: "notes.md",
    content: "hello",
    byte_size: 5,
    is_public: false,
    version: 1,
    last_writer_kind: "user",
    last_writer_id: "u_me",
    origin: "you",
    source_detail: "",
    checked_version: 0,
    checked_at: null,
    departed_at: null,
    move_deadline_at: null,
    trashed_at: null,
    created_at: "2026-12-20T00:00:00Z",
    updated_at: "2026-12-20T00:00:00Z",
    ...overrides,
  };
}

describe("needsOriginCheck", () => {
  it("never flags owner-written files and flags unchecked agent/website/teammate versions", () => {
    expect(needsOriginCheck(makeFile({ origin: "you", version: 3, checked_version: 0 }))).toBe(
      false,
    );
    expect(needsOriginCheck(makeFile({ origin: "agent", version: 2, checked_version: 1 }))).toBe(
      true,
    );
    expect(needsOriginCheck(makeFile({ origin: "agent", version: 2, checked_version: 2 }))).toBe(
      false,
    );
    expect(needsOriginCheck(makeFile({ origin: "website", version: 1, checked_version: 0 }))).toBe(
      true,
    );
    expect(needsOriginCheck(makeFile({ origin: "teammate", version: 4, checked_version: 3 }))).toBe(
      true,
    );
  });
});

describe("buildMemoryTree and findNodePathByFileId", () => {
  it("builds [Space] -> You / Teammates -> folders -> files, excluding trashed and teammates' private files", () => {
    const spaces = [
      { id: "sp_eng", name: "Engineering" },
      { id: "sp_school", name: "Fall Semester" },
    ];
    const files: MemoryFileRecord[] = [
      makeFile({
        id: "mf_own_nested",
        space_id: "sp_eng",
        path: "architecture/auth/tokens.md",
        origin: "agent",
        version: 2,
        checked_version: 1,
      }),
      makeFile({ id: "mf_own_root", space_id: "sp_eng", path: "readme.md", is_public: true }),
      makeFile({
        id: "mf_trashed",
        space_id: "sp_eng",
        path: "deleted.md",
        trashed_at: "2026-12-22T00:00:00Z",
      }),
      makeFile({
        id: "mf_mate_pub",
        space_id: "sp_eng",
        owner_user_id: "u_sam",
        owner_display_name: "Sam",
        path: "runbooks/deploy.md",
        is_public: true,
        origin: "teammate",
      }),
      makeFile({
        id: "mf_mate_priv",
        space_id: "sp_eng",
        owner_user_id: "u_sam",
        owner_display_name: "Sam",
        path: "secret.md",
        is_public: false,
      }),
      makeFile({
        id: "mf_departed",
        space_id: null,
        departed_at: "2026-12-21T00:00:00Z",
        move_deadline_at: "2027-01-20T00:00:00Z",
        path: "old-space/notes.md",
      }),
    ];

    const tree = buildMemoryTree(spaces, files, "u_me");
    expect(tree.map((n) => n.name)).toEqual([
      "Engineering",
      "Fall Semester",
      "Moved or left Spaces",
    ]);

    const eng = tree[0]!;
    expect(eng.children.map((c) => c.kind)).toEqual(["owner_root", "teammates_root"]);

    const you = eng.children[0]!;
    // Folders come before files.
    expect(you.children.map((c) => `${c.kind}:${c.name}`)).toEqual([
      "folder:architecture",
      "file:readme.md",
    ]);

    const teammates = eng.children[1]!;
    expect(teammates.read_only).toBe(true);
    expect(teammates.children).toHaveLength(1);
    expect(teammates.children[0]!.name).toBe("Sam");
    expect(findNodePathByFileId(tree, "mf_mate_priv")).toBeNull();
    expect(findNodePathByFileId(tree, "mf_trashed")).toBeNull();

    const jumpOwn = findNodePathByFileId(tree, "mf_own_nested");
    expect(jumpOwn?.map((n) => `${n.kind}:${n.name}`)).toEqual([
      "space:Engineering",
      "owner_root:You",
      "folder:architecture",
      "folder:auth",
      "file:tokens.md",
    ]);
    expect(jumpOwn?.[jumpOwn.length - 1]?.needs_check).toBe(true);

    const jumpMate = findNodePathByFileId(eng, "mf_mate_pub");
    expect(jumpMate?.map((n) => `${n.kind}:${n.name}`)).toEqual([
      "space:Engineering",
      "teammates_root:Teammates",
      "teammate:Sam",
      "folder:runbooks",
      "file:deploy.md",
    ]);
    expect(jumpMate?.[jumpMate.length - 1]?.read_only).toBe(true);

    const jumpDeparted = findNodePathByFileId(tree, "mf_departed");
    expect(jumpDeparted?.map((n) => n.name)).toEqual([
      "Moved or left Spaces",
      "You",
      "old-space",
      "notes.md",
    ]);
  });
});
