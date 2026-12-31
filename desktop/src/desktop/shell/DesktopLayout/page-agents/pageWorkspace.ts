/** The pages of Misty that agents can be asked beside. */
export type AgentsPage = "browser" | "files";

export const agentsPageName: Record<AgentsPage, string> = { browser: "Browser", files: "Files" };

const prefix = "page:";

/** Stands in for a workspace, so the chats beside a page are kept apart from Work's. One account's own. */
export const pageWorkspaceId = (page: AgentsPage, account: string) => `${prefix}${page}:${account}`;

const buddyPrefix = `${prefix}global:`;

/** Buddy's chats, on every page and on screen, belong to no folder or workspace. One account's own. */
export const buddyWorkspaceId = (account: string) => `${buddyPrefix}${account}`;

export const isBuddyWorkspace = (workspaceId?: string | null): boolean =>
  Boolean(workspaceId?.startsWith(buddyPrefix));

export function agentsPageOf(workspaceId?: string | null): AgentsPage | undefined {
  if (!workspaceId?.startsWith(prefix)) return undefined;
  const page = workspaceId.slice(prefix.length).split(":")[0];
  return page === "browser" || page === "files" ? page : undefined;
}
