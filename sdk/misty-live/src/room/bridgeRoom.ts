import type { Awareness } from "y-protocols/awareness";
import type * as Y from "yjs";
import type { Unsubscribe } from "./types.js";
import type { MistyError } from "./errors.js";

export interface BridgeRoom {
  doc: Y.Doc;
  awareness: Awareness;
  synced: Promise<void>;
  lost(): MistyError | null;
  onLost(listener: () => void): Unsubscribe;
  onConnection?(listener: (connected: boolean) => void): Unsubscribe;
  onProblem?(listener: (problem: MistyError) => void): Unsubscribe;
  onOption?(listener: (message: Record<string, unknown>) => void): Unsubscribe;
  sendOption?(message: Record<string, unknown>): boolean;
  resend?(clients: number[]): void;
  close(): void;
}
