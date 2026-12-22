import type { ReactNode } from "react";
import type { AiSurfaceAdapter } from "@/features/agents";
import { createPort } from "@/shared/lib/seams";
import type { MentionableAgent } from "./use_space_message_spans_store";

// Desktop-only. The sole entry point is a person clicking the Workbench action.
export interface TeamRequest {
  sender: string;
  spaceId: string;
  conversationId: string;
  threadId?: string;
  channelName: string;
  agent: MentionableAgent;
  text: string;
}
export const teamHandoff = createPort<(request: TeamRequest) => void>("a private Workbench draft");

export const chatAiSurface =
  createPort<(adapter: AiSurfaceAdapter | null) => void>("the chat's AI surface");

export const agentRequests = createPort<(agentId: string, text: string) => string | undefined>(
  "requests drafted to an agent",
);

export const agentReadiness = createPort<() => (agentId: string) => string>(
  "why a mentioned agent can't run here",
);

export interface MentionRunAsks {
  count: number;
  cards: ReactNode;
  phrase?: string;
}

export const mentionRunAsks = createPort<(runIds: readonly string[]) => MentionRunAsks>(
  "the asks of the mention runs this device runs",
);

export interface RemoteBotSummary {
  id: string;
  name: string;
  hostLabel: string;
}

export interface RemoteBotsBridge {
  useBots(scope: string | undefined): readonly RemoteBotSummary[];
  routeFor(botId: string): string;
}

export const remoteBotsPort = createPort<RemoteBotsBridge>(
  "the user's remote Bots in Work for @mentions and direct access",
);

export const channelHostingPort =
  createPort<typeof import("@/features/agents").ChannelHostingSection>("desktop channel hosting");
