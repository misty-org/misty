import { currentProfile, spaceWindow } from "@/features/app-windows";
import {
  isAPISessionTransitioning,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { invoke } from "@/native/invoke";
import type { WorkflowTemplate } from "./hub_automation";

export interface WorkflowOwner {
  account: string;
  profile: string;
  spaceId: string;
  generation: number;
}
export interface SavedModule {
  source: string;
  revision: string;
}
export interface ReviewedWorkflow {
  name: string;
  revision: string;
  owner: WorkflowOwner;
  template: WorkflowTemplate;
  parameterizedSource?: string;
  version: number;
}

export function workflowOwner(account: string, spaceId: string): WorkflowOwner {
  return { account, spaceId, profile: currentProfile().id, generation: readAPISessionGeneration() };
}

export function checkWorkflowOwner(owner: WorkflowOwner) {
  if (
    !owner.account ||
    !owner.spaceId ||
    isAPISessionTransitioning() ||
    owner.account !== readAPIAccountId() ||
    owner.generation !== readAPISessionGeneration() ||
    owner.profile !== currentProfile().id ||
    owner.spaceId !== spaceWindow().spaceId
  )
    throw new Error("Reopen workflow definitions in the original Space.");
}

type Operation =
  | { kind: "list" | "reveal" }
  | { kind: "read"; name: string }
  | { kind: "save"; name: string; expected: string | null; source: string }
  | { kind: "delete"; name: string; expected: string };

async function call<T>(owner: WorkflowOwner, request: Operation): Promise<T> {
  checkWorkflowOwner(owner);
  const { account, profile, spaceId } = owner;
  const result = await invoke<T>("agent_workflow_files", {
    scope: { account, profile, spaceId },
    request,
  });
  checkWorkflowOwner(owner);
  return result;
}
export const workflowFiles = {
  list: (owner: WorkflowOwner) => call<string[]>(owner, { kind: "list" }),
  reveal: (owner: WorkflowOwner) => call<null>(owner, { kind: "reveal" }),
  read: (owner: WorkflowOwner, name: string) =>
    call<SavedModule | null>(owner, { kind: "read", name }),
  save: (owner: WorkflowOwner, name: string, source: string, expected: string | null) =>
    call<SavedModule>(owner, { kind: "save", name, source, expected }),
  delete: (owner: WorkflowOwner, name: string, expected: string) =>
    call<null>(owner, { kind: "delete", name, expected }),
};

export async function verifyWorkflow(selection: ReviewedWorkflow) {
  const file = await workflowFiles.read(selection.owner, selection.name);
  if (file?.revision !== selection.revision)
    throw new Error(
      "This workflow changed. Reopen Definitions and review its steps before starting.",
    );
}
