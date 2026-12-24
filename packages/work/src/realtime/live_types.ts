/** Something that happened in a Space. Its ID only grows, so it also says how far a device has read. */
export interface SpaceEvent {
  id: number;
  space_id: string;
  type: string;
  actor_user_id?: string;
  entity_id?: string;
  payload: Record<string, unknown>;
  created_at: string;
}

export interface LiveViewer {
  user_id: string;
  active: boolean;
  place?: string;
  item_id?: string;
}

/** What the server sends by itself. Answers from computers and calls come as other types. */
export type LiveMessage =
  | {
      type: "replay";
      events: SpaceEvent[];
      resync_required: boolean;
      newest_event_id?: number;
      connection_id?: string;
    }
  | { type: "event"; event: SpaceEvent }
  | { type: "control"; action: string; space_id: string }
  | { type: "presence"; space_id: string; viewers: LiveViewer[] }
  | {
      type: "typing";
      space_id: string;
      conversation_id: string;
      thread_id?: string;
      user_id: string;
      active: boolean;
    };
