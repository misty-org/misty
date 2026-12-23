/** A folder on a computer, named without saying where it is: a folder the owner linked there, and the way from it. */
export interface Place {
  /** Stands for the linked folder. Only that computer can read it. */
  root: string;
  /** The way from it, such as "work/storefront". Its own is "". */
  path: string;
}
export interface PlaceFolder extends Place {
  name: string;
  repository?: boolean;
}

/** A repository's checkout: its main folder or one of its worktrees. */
export interface ListedCheckout {
  /** Stands for its folder. Only that computer can read it. */
  id: string;
  name: string;
  branch: string;
  main?: boolean;
  /** Its folder is gone, so it can't be opened. */
  prunable?: boolean;
  bare?: boolean;
  /** The workspace that opens it, when there is one. */
  workspace?: string;
}
export interface ListedRepository {
  id: string;
  name: string;
  git: boolean;
  pinned?: boolean;
  workspace?: string;
  checkouts: ListedCheckout[];
  /** Why its checkouts couldn't be read. */
  problem?: string;
}
export interface ListedWorkspace {
  id: string;
  name: string;
  /** False when that computer has no folder for it. */
  linked: boolean;
}
/** A computer's workspaces as its own sidebar shows them. */
export interface WorkspaceTree {
  repositories: ListedRepository[];
  /** Workspaces that are no repository's checkout. */
  others: ListedWorkspace[];
  /** Taken off the list. Their folders are still there. */
  removed: { id: string; name: string }[];
}

/** What a repository runs in each new worktree. The owner has to allow this version of it first. */
export interface WorktreeSetup {
  file: string;
  sha256: string;
  command: string;
}

export type WorkspaceChange =
  | { name: string }
  | { pinned: boolean }
  /** Taking a repository's main checkout off the list takes its other checkouts along. */
  | { archived: boolean }
  | { deleted: true };

type Opened = { workspace: { id: string; name: string } };
type Done = Record<string, never>;

/** What another device can ask about the workspaces on a computer. No answer says where a folder is. */
export interface WorkspaceRequests {
  "workspaces.list": { args: Record<string, never>; answer: WorkspaceTree };
  /** The folders in a place. Without one, the folders the owner linked. */
  "workspaces.folders": { args: { place?: Place }; answer: { folders: PlaceFolder[] } };
  /** Opens a folder as a workspace, or the workspace that has it already. */
  "workspaces.add": { args: { place: Place } | { checkout: string }; answer: Opened };
  "workspaces.clone": { args: { url: string; place: Place }; answer: Opened };
  "workspaces.worktree": {
    args: {
      workspace: string;
      branch: string;
      /** Checks out a branch that is there already, instead of making one. */
      existing?: boolean;
      /** Where a new branch starts. Left out, it starts from the checkout. */
      base?: string;
      /** The folder it is put in. Left out, it goes next to the repository. */
      place?: Place;
    };
    /** `setup` is given while the owner hasn't allowed it. `setupProblem` says why an allowed one failed. */
    answer: Opened & { setup?: WorktreeSetup; setupProblem?: string };
  };
  /** Allows the setup that was shown and runs it in a new worktree. */
  "workspaces.setup": { args: { workspace: string; sha256: string }; answer: Done };
  "workspaces.change": { args: { workspace: string; change: WorkspaceChange }; answer: Done };
  /** How this computer names new branches, and whether a worktree can go next to the repository. */
  "workspaces.worktree.defaults": {
    args: { workspace: string };
    answer: { prefix: string; startFromRemote: boolean; beside: boolean };
  };
}
