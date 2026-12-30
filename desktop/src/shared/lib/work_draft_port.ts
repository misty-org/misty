import { createPort } from "./seams";

export interface WorkDraftPortTarget {
  id: string;
  name: string;
  kind?: "thread" | "new-thread";
  folderPath?: string;
  checkoutPath?: string;
  branch?: string;
}

/** Puts text in a Build thread's composer without sending it. */
export const workDraftPort = createPort<{
  targets(): WorkDraftPortTarget[];
  open(workspaceId: string, text: string): string | void;
  /** Appends text to the target's unsent composer draft without navigating away. */
  append?(workspaceId: string, text: string): string | void;
  /** Route for opening a resolved target thread. */
  route?(workspaceId: string): string | undefined;
}>("Work drafts");
