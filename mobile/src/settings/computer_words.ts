/** What another device did on a computer, in plain words. Anything newer is said by its own name. */
const kinds: Record<string, string> = {
  agents: "Agents",
  app: "Waited for an answer",
  approval: "Answered an approval",
  bot: "Bots",
  changes: "Read changes",
  computer: "Computer settings",
  device: "Devices",
  environment: "Environment",
  extensions: "Skills and MCP servers",
  files: "Files",
  folder: "Read a folder",
  git: "Git",
  host: "Watched for changes",
  issues: "Issues",
  items: "Issues and pull requests",
  project: "Editor",
  projection: "Kept in step",
  providers: "Checked agents",
  pulls: "Pull requests",
  remote: "Sent to an agent",
  runs: "Read running work",
  status: "Checked how it is",
  terminal: "Terminal",
  turn: "Steered an agent",
  usage: "Read usage",
  workspace: "Workspace files",
  workspaces: "Workspaces",
};
export const logName = (op: string) => kinds[op.split(".")[0] ?? ""] ?? op;

export const folderAccessNames = {
  change: "Read and change",
  ask: "Read, ask to change",
  read: "Read, never change",
  never_change: "Ask to read, never change",
  nothing: "Not allowed",
} as const;

export const writingStyles = { repo_conventions: "Repository conventions", conventional_commits: "Conventional commits", custom: "Custom" } as const;
export const mergeMethods = { repository: "Repository default", squash: "Squash", merge: "Merge commit", rebase: "Rebase" } as const;

/** An empty field is no cap. Undefined when it isn't a number the computer takes. */
export function readCap(text: string, most: number, whole: boolean): number | undefined {
  const typed = text.trim();
  if (!typed) return 0;
  const value = Number(typed);
  if (!Number.isFinite(value) || value < 0 || value > most) return undefined;
  return whole ? Math.round(value) : Math.round(value * 100) / 100;
}

/**
 * The conversation a computer's agent works for. A session is named after its conversation, and one that the desktop
 * app started also names the agent, the account and the run, each on a line of its own.
 */
export function conversationOf<Known extends { id: string }>(session: string, conversations: readonly Known[]): Known | undefined {
  const named = session.split("\n");
  const id = named.length === 4 ? named[2] : session;
  return conversations.find((known) => known.id === id);
}
