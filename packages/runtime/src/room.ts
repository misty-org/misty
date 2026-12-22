import type { Awareness } from "y-protocols/awareness";
import type * as Y from "yjs";
import type { MistyError } from "./errors.js";
import type { RoomHistory } from "./history.js";
import type { Identity, Unsubscribe } from "./types.js";

export const FILE_META = "misty:file";

export interface Room {
  readonly id: string;
  readonly doc: Y.Doc;
  readonly awareness: Awareness;
  readonly synced: Promise<void>;
  readonly lost: MistyError | null;
  readonly connected: boolean;
  onLost(listener: (error: MistyError) => void): Unsubscribe;
  onError(listener: (error: MistyError) => void): Unsubscribe;
  onConnection(listener: (connected: boolean) => void): Unsubscribe;
  readonly history: RoomHistory;
  identity(clientId: number): Identity | null;
  destroy(): void;
}
