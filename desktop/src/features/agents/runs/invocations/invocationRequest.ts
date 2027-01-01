import type { OpenPage } from "@misty/agent-kit/runs/openPage";
import type { DelegationTarget } from "@features/agents/runs/local-run/delegationTarget";

export interface AiInvocationRequest {
  engineId?: string;
  images?: { mimeType: string; dataUrl: string }[];
  files?: { name: string; mimeType: string; dataUrl: string }[];
  /** The page of Misty the person has open beside the chat. */
  page?: OpenPage;
  spaceId?: string;
  historyTurns?: { prompt: string; reply?: string; created_at: string }[];
  agentId?: string;
  trigger: "message" | "delegated";
  prompt: string;
  conversationId?: string;
  /** Desktop workspace checkout folder path (host-verified against linked project grants). */
  workspaceFolder?: string;
  collaborationMode?: "act" | "plan";
  parentRunId?: string;
  delegatedFrom?: string;
  /** Forces a fresh engine session even if a cached local session exists (e.g. computer handoff). */
  fresh?: boolean;
  /** Local preflight only. Never accept the mode or scope from the tool payload. */
  delegationTarget?: DelegationTarget & { verify(): void };
  permissionMode?: string;
  /** One of Buddy's chats, which always have Full access. */
  buddyChat?: boolean;
  /** The files as the thread shows them. */
  shownFiles?: { name: string; mime: string; size: number }[];
  /** The settings the message is sent with, for the window that shows it. */
  turnSettings?: unknown;
  idempotencyKey: string;
}
