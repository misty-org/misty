import { FILE_META, openRoomClient, type Transport, type TransportEvents } from "@misty/runtime";
import { roomPeople, sameRoomPeople, type RoomPerson } from "@misty/work/realtime/room_people";
import type * as Y from "yjs";
import { loadCanvas } from "@/features/spaces/canvas/canvas_codec";
import { loadWhiteboard } from "@/features/spaces/whiteboard/whiteboard_codec";
import { tell, type Opening, type RoomHeard } from "./bridge";

/** How long opening waits for the room before the file opens as a copy of its own. */
const patience = 8_000;
const LOADING = "init-load";

/** A board in its live room. */
export interface LiveBoard {
  room: ReturnType<typeof openRoomClient>;
  editable: boolean;
  /** Whether a change came from the room, or from opening the file, and not from this person. */
  isTheirs(from: unknown): boolean;
}

const joined = new Map<number, TransportEvents>();
let rooms = 0;

const fromBase64 = (text: string) => Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0));
function toBase64(bytes: Uint8Array) {
  let text = "";
  for (let at = 0; at < bytes.length; at += 0x8000) text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  return btoa(text);
}

/** The app holds the socket, as this page has no network. It knows the file and its Space by itself. */
const throughTheApp: Transport = {
  open(request, events) {
    const room = ++rooms;
    joined.set(room, events);
    tell({ type: "room", room, act: "join", ...(request.url ? { url: request.url } : {}) });
    return {
      sendBinary: (frame) => tell({ type: "room", room, act: "frame", data: toBase64(frame) }),
      sendText: (message) => tell({ type: "room", room, act: "text", message }),
      close() {
        if (joined.delete(room)) tell({ type: "room", room, act: "leave" });
      },
    };
  },
};

export function hearRoom(room: number, heard: RoomHeard) {
  const events = joined.get(room);
  if (!events) return;
  switch (heard.type) {
    case "opened": {
      const { message } = heard;
      return events.opened({
        room: String(message.room ?? ""),
        role: message.role === "view" ? "view" : "edit",
        options: {},
        seats: 0,
        max_bytes: 0,
        identity: { kind: "person", id: "", name: "" },
      });
    }
    case "text":
      return events.text(heard.message);
    case "frame":
      return events.binary(fromBase64(heard.data));
    case "closed":
      joined.delete(room);
      return events.closed(heard.code, heard.reason);
  }
}

/** Joins the file's room, or answers with nothing when it can't be reached. */
export async function joinBoard(opening: Opening): Promise<LiveBoard | null> {
  const room = openRoomClient({ transport: throughTheApp, space: "", key: `file:${opening.id}`, options: { file: opening.id, gc: true } });
  try {
    await Promise.race([
      room.synced,
      new Promise((_, reject) => window.setTimeout(() => reject(new Error("The live room couldn't be reached.")), patience)),
    ]);
  } catch (problem) {
    room.close();
    tell({ type: "live", on: false, editable: opening.editable });
    tell({ type: "notice", text: `${problem instanceof Error ? problem.message : "The live room couldn't be reached."} Opened as your own copy.` });
    return null;
  }
  const meta = room.doc.getMap<unknown>(FILE_META);
  if (meta.get("loaded") === undefined) {
    // The first one in brings the file. Everyone after them gets it from the room.
    const load: (doc: Y.Doc, text: string) => void = opening.kind === "canvas" ? loadCanvas : loadWhiteboard;
    room.doc.transact(() => {
      load(room.doc, opening.text);
      meta.set("loaded", 1);
    }, LOADING);
  }

  let people: RoomPerson[] = [];
  const look = () => {
    const now = roomPeople(room.awareness.getStates(), room.doc.clientID, opening.me.id);
    if (sameRoomPeople(people, now)) return;
    people = now;
    tell({ type: "people", people });
  };
  room.awareness.on("change", look);
  look();
  room.onConnection((on) => tell({ type: "live", on, editable: room.latest?.role !== "view" }));
  room.onLost((problem) => tell({ type: "notice", text: problem.message }));
  // Saying it can only be read is not a problem to report.
  room.onProblem((problem) => problem.code !== "read_only" && tell({ type: "notice", text: problem.message }));
  window.addEventListener("pagehide", () => room.close());
  const editable = room.latest?.role !== "view";
  tell({ type: "live", on: true, editable });
  return { room, editable, isTheirs: (from) => from === room.origin || from === LOADING };
}
