import type { AiInvocationState } from "./invocationEventTypes";

export interface AiInvocationCreated {
  invocationId: string;
  conversationId?: string;
  state: AiInvocationState;
  eventsUrl: string;
}

export type * from "./invocationEventTypes";
