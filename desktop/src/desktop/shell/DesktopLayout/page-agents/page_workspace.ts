/** The pages of Misty that agents can be asked beside. */
export type AgentsPage = "browser" | "files";

export const agentsPageName: Record<AgentsPage, string> = { browser: "Browser", files: "Files" };

const prefix = "page:";

/** Stands in for a workspace, so the chats beside a page are kept apart from Work's. One account's own. */
export const pageWorkspaceId = (page: AgentsPage, account: string) => `${prefix}${page}:${account}`;

export function agentsPageOf(workspaceId?: string | null): AgentsPage | undefined {
  if (!workspaceId?.startsWith(prefix)) return undefined;
  const page = workspaceId.slice(prefix.length).split(":")[0];
  return page === "browser" || page === "files" ? page : undefined;
}
