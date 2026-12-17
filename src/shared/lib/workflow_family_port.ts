import { createPort } from "./seams";

// Desktop projection only. Never forward other workflows, instructions or
// results from the owner’s Space-wide history into the thread pane.
export interface WorkflowFamilyQuery {
  verify(): void;
  account: string;
  spaceId: string;
  channelId: string;
  threadId: string;
  prompt?: { nonce: string; text: string };
}
export interface WorkflowFamily {
  id: string;
  name: string;
  stepId?: string;
  members: {
    branch: number;
    threadId: string;
    title: string;
    count: number;
    waiting: boolean;
    cancelled: boolean;
  }[];
}
export const workflowFamilyPort =
  createPort<
    (query: WorkflowFamilyQuery, signal: AbortSignal) => Promise<WorkflowFamily | undefined>
  >("Workflow branches");
