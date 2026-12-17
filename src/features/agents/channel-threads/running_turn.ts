import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";
import type { EngineOutput } from "@/features/agents/turns/turn_item_types";
import type { ThreadPlace, CoreTaskRef } from "./thread_types";

export interface RunningTurn {
  place: ThreadPlace;
  runnerUserId: string;
  agentId: string;
  nonce: string;
  connectionId: string;
  replyTo: string;
  senderUserId: string;
  coreTask?: CoreTaskRef;
  invocationId?: string;
  storedId?: string;
  storing?: Promise<void>;
  stopRequested: boolean;
  liveSeq: number;
  waiting: AiInvocationEvent[];
  outputs: EngineOutput[];
  itemized: boolean;
  liveTimer?: ReturnType<typeof setTimeout>;
  storeTimer?: ReturnType<typeof setTimeout>;
  sending: Promise<void>;
  unsubscribe?: () => void;
  finished: boolean;
  pulled: boolean;
}
