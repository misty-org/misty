export type ErrorCode =
  | "permission_denied"
  | "not_found"
  | "conflict"
  | "invalid"
  | "unsupported"
  | "cancelled"
  | "closed"
  | "internal"
  | RoomProblemCode;

export type RoomProblemCode =
  | "too_large"
  | "too_large_warning"
  | "stalled"
  | "read_only"
  | "save_failed"
  | "reloaded";

export interface RoomWireOptions {
  history?: boolean;
  gc?: boolean;
  file?: string;
  mode?: "yjs" | "oplog";
}

export interface RoomPerson {
  kind: "person" | "integration";
  id: string;
  name: string;
}

export interface RoomOpened {
  type?: "opened";
  room: string;
  role: "edit" | "view";
  options: RoomWireOptions;
  seats: number;
  max_bytes: number;
  identity: RoomPerson;
  conn?: string;
}
