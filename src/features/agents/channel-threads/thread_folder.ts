import { invoke } from "@/native/invoke";

export interface ThreadFolderTarget {
  spaceId: string;
  projectId: string;
  channelId: string;
  threadId: string;
}

export interface ThreadFolderStayed {
  path: string;
  reason: string;
}

export interface ThreadFolderPulled {
  version: number | null;
  files: number;
  written: number;
  fetched: number;
  stayed_elsewhere: ThreadFolderStayed[];
}

export interface ThreadFolderPushed {
  version: number;
  files: number;
  uploaded: number;
  stayed_local: ThreadFolderStayed[];
}

export interface ThreadFolderVersion {
  version: number;
  turn_nonce: string | null;
  created_at: string;
}

export interface ThreadFolderPendingPush {
  turnNonce: string;
  baseVersion: number;
}

export interface ThreadFolderStatus {
  localVersion: number | null;
  pendingPush: ThreadFolderPendingPush | null;
}

const targetArgs = (target: ThreadFolderTarget) => ({
  spaceId: target.spaceId,
  projectId: target.projectId,
  channelId: target.channelId,
  threadId: target.threadId,
});

export function threadFolderStatus(target: ThreadFolderTarget): Promise<ThreadFolderStatus> {
  return invoke<ThreadFolderStatus>("thread_folder_status", targetArgs(target));
}

export function threadFolderPull(target: ThreadFolderTarget): Promise<ThreadFolderPulled> {
  return invoke<ThreadFolderPulled>("thread_folder_pull", targetArgs(target));
}

export function threadFolderPush(
  target: ThreadFolderTarget,
  turnNonce: string,
  connectionId: string,
): Promise<ThreadFolderPushed> {
  return invoke<ThreadFolderPushed>("thread_folder_push", {
    ...targetArgs(target),
    turnNonce,
    connectionId,
  });
}

export function threadFolderVersions(
  target: ThreadFolderTarget,
  page: { before?: number; limit?: number } = {},
): Promise<ThreadFolderVersion[]> {
  return invoke<ThreadFolderVersion[]>("thread_folder_versions", {
    ...targetArgs(target),
    before: page.before ?? null,
    limit: page.limit ?? null,
  });
}

export function threadFolderRestore(
  target: ThreadFolderTarget,
  version: number,
  turnNonce: string,
  connectionId: string,
): Promise<ThreadFolderPushed> {
  return invoke<ThreadFolderPushed>("thread_folder_restore", {
    ...targetArgs(target),
    version,
    turnNonce,
    connectionId,
  });
}
