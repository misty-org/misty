// T3 ProjectScript and T3ProjectFileScript (3230a8a3, MIT © 2026 T3 Tools Inc.).
// Persist only the copyable fields. The checkout cannot enable an execution
// hook, a preview URL, or a shortcut by putting it in t3.json.
import { mutateState, readDeviceState } from "@/features/settings";
import { readWorkspaceVersion } from "./workbench/workspaces/files/workspace_files";

export type ProjectActionOwner = {
  account: string;
  profile: string;
  spaceId: string;
  projectId: string;
  root: string;
};
export const icons = ["play", "test", "lint", "configure", "build", "debug"] as const;
export const maxActions = 50;
export const maxCommand = 4096;
export const maxName = 80;
export type ProjectAction = { name: string; command: string; icon: (typeof icons)[number] };
type Saved = { scripts: ProjectAction[] };

export async function actionKey({
  account,
  profile,
  spaceId,
  projectId,
  root,
}: ProjectActionOwner) {
  const values = [account, profile, spaceId, projectId, root];
  if (!values.every(Boolean)) throw Error("Choose a linked checkout.");
  // Keep paths out of settings keys. A new checkout, account, profile or
  // Space must never inherit a command from another one.
  const bytes = new TextEncoder().encode(JSON.stringify(values));
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return "project-actions.v1:" + Array.from(hash, (n) => n.toString(16).padStart(2, "0")).join("");
}

function singleLine(value: unknown, limit: number): value is string {
  if (typeof value !== "string" || !value.trim() || value.length > limit) return false;
  // Never put control characters or a hidden carriage return on the clipboard.
  return !/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u.test(value);
}

// Local settings are not a credential vault. Reject obvious embedded
// credentials before rendering a repository suggestion or persisting text.
function hasLiteralCredentials(text: string) {
  return (
    /\b(?:sk-(?:proj-|ant-)?[a-z0-9_-]{16,}|gh[pousr]_[a-z0-9_]{16,}|github_pat_[a-z0-9_]{16,})\b/i.test(
      text,
    ) ||
    /(?:token|api[_-]?key|password|secret)\s*=["']?[a-z0-9_./+-]/i.test(text) ||
    /(?:--(?:token|api[_-]?key|password|secret)|bearer)\s+["']?[a-z0-9_./+-]/i.test(text) ||
    /https?:\/\/[^/\s:@]+:[^/\s@]+@/i.test(text)
  );
}

export function actionFrom(value: unknown): ProjectAction {
  if (!value || typeof value !== "object") throw Error("Invalid action.");
  const { name, command, icon = "play" } = value as Partial<ProjectAction>;
  if (!singleLine(name, maxName) || !singleLine(command, maxCommand) || !icons.includes(icon))
    throw Error("Enter a name and a single line of command text without control characters.");
  if (hasLiteralCredentials(name) || hasLiteralCredentials(command))
    throw Error("Leave credentials out of project actions. Use an environment variable instead.");
  return { name: name.trim(), command: command.trim(), icon };
}

export function duplicate(rows: readonly ProjectAction[], item: ProjectAction) {
  return rows.some(
    (row) => row.name.toLowerCase() === item.name.toLowerCase() || row.command === item.command,
  );
}

function decode(value: unknown): ProjectAction[] {
  if (
    !value ||
    typeof value !== "object" ||
    !("scripts" in value) ||
    !Array.isArray(value.scripts) ||
    value.scripts.length > maxActions
  )
    throw Error("Invalid action list.");
  return value.scripts.map(actionFrom);
}

export async function importableActions(owner: ProjectActionOwner) {
  // The native Workbench reader checks window, account and the canonical
  // checkout boundary. Never call a manifest loader with background hooks.
  const file = await readWorkspaceVersion(owner, "t3.json");
  if (file.truncated || file.kind !== "text" || !file.text || file.text.length > 512 * 1024)
    throw Error("Invalid project file.");
  const config: unknown = JSON.parse(file.text);
  if (config && typeof config === "object" && !Array.isArray(config) && !("scripts" in config))
    return [];
  return decode(config);
}

export async function readActions(scope: string) {
  const { state } = await readDeviceState<Saved>(scope);
  return state === null ? [] : decode(state);
}

export async function saveActions(
  scope: string,
  previous: ProjectAction[],
  next: ProjectAction[],
  current: () => boolean,
) {
  const scripts = decode({ scripts: next });
  const saved = await mutateState<Saved>(
    scope,
    () => ({ scripts: [] }),
    (value) => {
      if (!current() || JSON.stringify(decode(value)) !== JSON.stringify(previous))
        throw Error("Reopen project actions to see the latest changes.");
      return { scripts };
    },
  );
  return saved.scripts;
}
