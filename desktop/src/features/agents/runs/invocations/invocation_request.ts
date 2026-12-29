import type { OpenPage } from "@misty/work/runs/open_page";
import type { DelegationTarget } from "@/features/agents/runs/local-run/delegation_target";
import type {
  AiArtifactKind,
  AiCaptureAttachment,
  AiContextReference,
  AiInvocationDeviceContext,
  AiSelectionSnapshot,
  AiSurfaceId,
} from "@misty/work/runs/invocation_types";

type AiInvocationMode = "quick" | "drawer";
type AiTrigger =
  "message" | "selection" | "object" | "event" | "handoff" | "continuation" | "delegated";
export interface AiInvocationRequest {
  engineId?: string;
  images?: { mimeType: string; dataUrl: string }[];
  files?: { name: string; mimeType: string; dataUrl: string }[];
  /** The page of Misty the person has open beside the chat. */
  page?: OpenPage;
  spaceId?: string;
  profile?: string;
  historyTurns?: { invocation_id?: string; prompt: string; reply?: string; created_at: string }[];
  agentId?: string;
  taskId?: string;
  executionMode?: "user" | "agent";
  windowLabel?: string;
  mode: AiInvocationMode;
  surfaceId: AiSurfaceId;
  trigger: AiTrigger;
  prompt: string;
  context: AiContextReference[];
  selection?: AiSelectionSnapshot;
  capture?: AiCaptureAttachment;
  attachmentIds?: string[];
  attachmentNames?: Record<string, string>;
  deviceContexts?: AiInvocationDeviceContext[];
  thinkingMode?: "normal" | "deep";
  modelId?: string;
  reasoningEffort?: "" | "low" | "medium" | "high" | "xhigh";
  requestedArtifactKind?: AiArtifactKind;
  conversationId?: string;
  /** Desktop workspace checkout folder path (host-verified against linked project grants). */
  workspaceFolder?: string;
  collaborationMode?: "act" | "plan";
  parentRunId?: string;
  notebookKey?: string;
  delegatedFrom?: string;
  /** Local preflight only. Never accept the mode or scope from the tool payload. */
  delegationTarget?: DelegationTarget & { verify(): void };
  evalTurnLimit?: number;
  permissionMode?: string;
  idempotencyKey: string;
  timezone?: string;
}
