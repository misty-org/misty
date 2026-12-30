import type { AiInvocationState } from "./invocation_event_types";

export type AiSurfaceId =
  "global" | "space.chat" | "browser" | "extensions" | "files" | "agents" | "settings";
export interface AiCitation {
  id: string;
  kind: string;
  title: string;
  href: string;
  revision?: string | number;
  excerpt?: string;
}
export interface AiInvocationCreated {
  invocationId: string;
  conversationId?: string;
  state: AiInvocationState;
  eventsUrl: string;
}

export type * from "./invocation_event_types";
