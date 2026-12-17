import { beforeEach, expect, it, vi } from "vitest";
import { requestArchive } from "./workspace_archive";
import { useConfirmRequest } from "@/shared/lib/confirm_action";
import type { LocalWorkspaceEntry } from "./catalog";

const host = vi.hoisted(() => ({ get: vi.fn(), update: vi.fn(), clean: vi.fn() }));
vi.mock("./catalog", () => ({ currentWorkspace: host.get, updateLocalWorkspace: host.update }));
vi.mock("./files/workspace_drafts", () => ({ canArchiveWorkspace: host.clean }));
const item = { id: "a", name: "One", projectId: "p" } as LocalWorkspaceEntry;
beforeEach(() => {
  host.get.mockReset().mockReturnValue(item);
  host.update.mockReset();
  host.clean.mockReset().mockReturnValue(true);
});
it.each(["cancel", "dirty", "moved", "renamed", "removed", "confirm"])(
  "rechecks the reviewed workspace before archive (%s)",
  async (mode) => {
    let current = true;
    const done = requestArchive("scope", item, () => current);
    const question = useConfirmRequest.getState().request!;
    expect(question.title).toContain("One");
    expect(host.update).not.toHaveBeenCalled();
    if (mode === "dirty") host.clean.mockReturnValue(false);
    if (mode === "moved") current = false;
    if (mode === "renamed") host.get.mockReturnValue({ ...item, name: "Two" });
    if (mode === "removed") host.get.mockReturnValue(undefined);
    question.answer(mode !== "cancel");
    await done;
    if (mode === "confirm")
      expect(host.update).toHaveBeenCalledExactlyOnceWith("scope", "a", { archived: true });
    else expect(host.update).not.toHaveBeenCalled();
  },
);
