import type { LocalWorkspaceEntry } from "@misty/work/workspaces/workspace_list";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "@/model/kept";

/** Active workspaces created before workspaces belonged to a Space. */
export const withoutSpace = (items: readonly LocalWorkspaceEntry[]) =>
  items.filter((item) => !item.spaceId && !item.archived);

/** Maps each team ID to the Space that owns it. */
export const teamSpaceMap = (teams: readonly { id: string; space_id: string }[]) =>
  new Map(teams.map((team) => [team.id, team.space_id] as const));

/** Default target Space for an un-spaced workspace: its linked team's Space, or the open Space. */
export const defaultSpaceOf = (
  item: Pick<LocalWorkspaceEntry, "projectId">,
  teamSpaces: ReadonlyMap<string, string>,
  openSpaceId: string,
  validSpaceIds?: ReadonlySet<string>,
): string => {
  const fromTeam = item.projectId ? teamSpaces.get(item.projectId) : undefined;
  if (fromTeam && (!validSpaceIds || validSpaceIds.has(fromTeam))) return fromTeam;
  return openSpaceId;
};

/** Final workspace -> Space assignments before confirming the move. */
export function buildMoveMap(
  waiting: readonly LocalWorkspaceEntry[],
  picked: ReadonlyMap<string, string>,
  teamSpaces: ReadonlyMap<string, string>,
  openSpaceId: string,
  validSpaceIds?: ReadonlySet<string>,
): Map<string, string> {
  return new Map(
    waiting.map((item) => {
      const chosen = picked.get(item.id);
      const target =
        chosen && (!validSpaceIds || validSpaceIds.has(chosen))
          ? chosen
          : defaultSpaceOf(item, teamSpaces, openSpaceId, validSpaceIds);
      return [item.id, target] as const;
    }),
  );
}

type MoveWorkspacesPromptState = {
  /** Whether Misty has already shown the one-time move prompt for this account. */
  asked: boolean;
  /** Explicitly reopened from the Work prompt after choosing "Keep for later". */
  open: boolean;
  markAsked: () => void;
  reopen: () => void;
  close: () => void;
};

export const useMoveWorkspacesPrompt = create<MoveWorkspacesPromptState>()(
  persist(
    (set) => ({
      asked: false,
      open: false,
      markAsked: () => set({ asked: true, open: false }),
      reopen: () => set({ open: true }),
      close: () => set({ asked: true, open: false }),
    }),
    {
      name: "move-workspaces-prompt",
      storage: keptOnPhone(),
      partialize: ({ asked }) => ({ asked }),
    },
  ),
);
