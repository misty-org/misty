import type { ReactNode } from "react";
import type { AiSurfaceAdapter } from "@/features/agents";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { createPort } from "@/shared/lib/seams";
import type { MentionableAgent } from "./use_space_message_spans_store";

export interface MentionRunner {
  expectOwnMentions(
    clientNonce: string | undefined,
    agents: readonly MentionableAgent[] | undefined,
    senderId: string | undefined,
  ): void;
  runOwnMentions(
    message: SpaceMessage,
    agents: readonly MentionableAgent[] | undefined,
    senderId: string | undefined,
  ): void;
}

export const mentionRunner = createPort<MentionRunner>("the runner of a chat's agent mentions");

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
  "the asks of the mention runs this computer runs",
);
