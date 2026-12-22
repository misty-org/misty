import type { HostStreamEvent } from "@/features/account/devices/remote_control";

function output(session: string, value: unknown): HostStreamEvent {
  return { event: "engine.output", session, output: value } as HostStreamEvent;
}

/** What a Bot's computer sends while an agent writes one message. */
export function writing(session: string, chunk: string): HostStreamEvent {
  return output(session, { type: "item_delta", data: { itemId: "m1", field: "text", chunk } });
}

export function said(session: string, turnId: string, id: string, text: string): HostStreamEvent {
  return output(session, {
    type: "item_upserted",
    data: { id, turnId, type: "assistant_message", status: "completed", text, streaming: false },
  });
}

/** An agent's last message, then the end of its turn. */
export function finished(session: string, turnId: string, text: string): HostStreamEvent[] {
  return [
    said(session, turnId, "m1", text),
    output(session, { type: "terminal", data: { turnId, outcome: "completed" } }),
  ];
}
