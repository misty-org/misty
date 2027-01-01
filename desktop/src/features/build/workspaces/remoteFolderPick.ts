import { create } from "zustand";
import {
  createProjectAccess,
  listDeviceFolders,
  listSshFolders,
  type OpenFolder,
} from "@features/agents/remote-projects";

/** A question for a folder on another computer, which `RemoteFolderDialog` asks. */
export interface RemoteFolderQuestion {
  title: string;
  /** The only computer to choose from, such as the one a repository is on. */
  hostId?: string;
  /** For a folder that new ones are made in. */
  parent?: boolean;
  /** The chosen folder's address. */
  answer(folder?: string): void;
}

export const useRemoteFolderQuestion = create<{ question?: RemoteFolderQuestion }>(() => ({}));

/** Asks for a folder on another computer. Answers its address, or nothing when the person stops. */
export function pickRemoteFolder(
  question: Omit<RemoteFolderQuestion, "answer">,
): Promise<string | undefined> {
  useRemoteFolderQuestion.getState().question?.answer();
  return new Promise((resolve) =>
    useRemoteFolderQuestion.setState({
      question: {
        ...question,
        answer(folder) {
          useRemoteFolderQuestion.setState({ question: undefined });
          resolve(folder);
        },
      },
    }),
  );
}

export interface RemoteListing {
  /** The folder being looked into. Without one these are the folders its owner opened. */
  path?: string;
  /** Where Back goes: a folder, or the first list. */
  up?: string | null;
  folders: {
    path: string;
    name: string;
    git: boolean;
    /** Can be looked into. */ whole: boolean;
  }[];
  /** There are more than are listed. */
  more: boolean;
}

const separatorOf = (path: string) => (/^(?:[a-zA-Z]:\\|\\\\)/.test(path) ? "\\" : "/");
const within = (path: string, folder: string) =>
  path === folder || path.startsWith(folder.replace(/[\\/]+$/, "") + separatorOf(folder));

const inside = (path: string, name: string) =>
  path.replace(/[\\/]+$/, "") + separatorOf(path) + name;

const byName = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name);

/** The folders a person can choose from there, at first or inside one of them. */
export async function listRemoteFolders(
  account: string,
  hostId: string,
  path?: string,
): Promise<RemoteListing> {
  const name = hostId.slice(hostId.indexOf(":") + 1);
  if (hostId.startsWith("ssh:")) {
    const found = await listSshFolders(name, path);
    return {
      path: found.path,
      up: found.parent ?? undefined,
      more: found.more,
      folders: found.folders.map((folder) => ({
        ...folder,
        path: inside(found.path, folder.name),
        whole: true,
      })),
    };
  }
  const open: OpenFolder[] = await listDeviceFolders(name);
  if (!path) return { folders: open.map((folder) => ({ ...folder, git: false })), more: false };
  const root = open
    .filter((folder) => (folder.whole ? within(path, folder.path) : folder.path === path))
    .sort((a, b) => b.path.length - a.path.length)[0];
  if (!root) throw new Error("That folder isn’t open to your other devices anymore.");
  const at = path === root.path ? null : path.slice(0, path.lastIndexOf(separatorOf(path)));
  if (!root.whole) return { path, up: null, folders: [], more: false };
  const access = createProjectAccess({ kind: "device", account, deviceId: name, root: path });
  const entries = await access.listDir();
  return {
    path,
    up: at,
    more: false,
    folders: entries
      .filter((entry) => entry.isDir && entry.name !== ".git")
      .map((entry) => ({
        name: entry.name,
        path: inside(path, entry.name),
        git: false,
        whole: true,
      }))
      .sort(byName),
  };
}
