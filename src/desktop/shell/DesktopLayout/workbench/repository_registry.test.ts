import { describe, expect, it } from "vitest";
import {
  addLocalRepository,
  getRepositoryRegistry,
  normalizeRepositoryPath,
  removeLocalRepository,
  toggleRepositoryFolded,
  updateLocalRepository,
} from "./repository_registry";

describe("device-local repository registry", () => {
  it("dedupes by normalized path, supports git and non-git folders, and toggles fold/pin/hide", () => {
    const scope = `test-repo-scope-${crypto.randomUUID()}`;
    expect(normalizeRepositoryPath("/Users/alice/code/misty///")).toBe("/Users/alice/code/misty");
    const first = addLocalRepository(scope, { path: "/Users/alice/code/misty/", isGit: true });
    expect(first?.name).toBe("misty");
    expect(first?.executionHostId).toBe("local");

    const dup = addLocalRepository(scope, { path: "/Users/alice/code/misty", isGit: true });
    expect(dup?.id).toBe(first?.id);
    expect(getRepositoryRegistry(scope)).toHaveLength(1);

    const folder = addLocalRepository(scope, { path: "/Users/alice/notes", isGit: false });
    expect(folder?.isGit).toBe(false);
    expect(getRepositoryRegistry(scope)).toHaveLength(2);

    toggleRepositoryFolded(scope, first!.id);
    expect(getRepositoryRegistry(scope).find((r) => r.id === first!.id)?.folded).toBe(true);

    updateLocalRepository(scope, first!.id, { pinned: true, hidden: true });
    expect(getRepositoryRegistry(scope).find((r) => r.id === first!.id)?.pinned).toBe(true);
    expect(getRepositoryRegistry(scope).find((r) => r.id === first!.id)?.hidden).toBe(true);

    // Re-adding unhides an existing repository without duplicating it
    addLocalRepository(scope, { path: "/Users/alice/code/misty" });
    expect(getRepositoryRegistry(scope).find((r) => r.id === first!.id)?.hidden).toBe(false);

    removeLocalRepository(scope, folder!.id);
    expect(getRepositoryRegistry(scope)).toHaveLength(1);
  });

  it("rejects empty paths", () => {
    const scope = `test-repo-empty-${crypto.randomUUID()}`;
    expect(addLocalRepository(scope, { path: "   " })).toBeUndefined();
    expect(getRepositoryRegistry(scope)).toHaveLength(0);
  });
});
