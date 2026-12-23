import { createPort } from "./seams";

/** Puts text in a workspace's composer without sending it. */
export const workDraftPort = createPort<{
  targets(): { id: string; name: string }[];
  open(workspaceId: string, text: string): void;
}>("Work drafts");
