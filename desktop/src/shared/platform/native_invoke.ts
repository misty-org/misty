import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { parseRemoteFolder, type RemoteFolder } from "@misty/work/project/remote_folder";
import { hasTauriInternals } from "./tauri";

type Args = Record<string, unknown>;
export type ElsewhereCall = (command: string, args: Args, folder: RemoteFolder) => Promise<unknown>;

/** Does a command for a folder on another computer. Set once when the app starts. */
export const elsewherePort: { call?: ElsewhereCall } = {};

/** The names a command's folder goes by. */
const FOLDER_ARGS = [
  "workspaceRoot",
  "root",
  "folder",
  "path",
  "repo",
  "cwd",
  "parent",
  "parentFolder",
  "worktree",
  "checkout",
  "repoPath",
  "projectPath",
  "dir",
  "repoRoot",
  "targetDir",
  "fromPath",
  "toPath",
  "gitIgnoreRoot",
  "worktreePath",
  "source",
];

function folderElsewhere(args: Args): RemoteFolder | undefined {
  for (const name of FOLDER_ARGS) {
    const value = args[name];
    const folder = typeof value === "string" ? parseRemoteFolder(value) : undefined;
    if (folder) return folder;
  }
  return undefined;
}

/** What this app tells one of the person's other devices. An answer can name a folder without working in it. */
const ANSWERS = new Set(["host_request_answer"]);

/** The computer a command is for, when that isn't this one. */
function elsewhere(args: Args): RemoteFolder | undefined {
  const found = folderElsewhere(args);
  if (found) return found;
  for (const value of Object.values(args)) {
    if (!value || typeof value !== "object" || ArrayBuffer.isView(value)) continue;
    const inside = folderElsewhere(value as Args);
    if (inside) return inside;
  }
  return undefined;
}

export function invoke<T>(command: string, args?: Args): Promise<T> {
  // Work in a folder on another computer never falls back to this one.
  const folder = args && elsewhere(args);
  if (folder && !ANSWERS.has(command)) {
    const call = elsewherePort.call;
    if (!call) return Promise.reject(new Error("That folder is on another computer."));
    return call(command, args, folder) as Promise<T>;
  }
  if (!hasTauriInternals()) {
    return Promise.reject(
      new Error(`Native command "${command}" is only available in the Misty app runtime.`),
    );
  }
  return tauriInvoke<T>(command, args);
}
