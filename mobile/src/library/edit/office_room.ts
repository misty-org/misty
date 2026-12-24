import { roomPeople, sameRoomPeople, type RoomPerson } from "@misty/work/realtime/room_people";
import { asksWhoIsIn, askWhoIsIn, awarenessOf, finalRoomCloses, readAwareness, roomCloses } from "@misty/work/realtime/room_wire";
import { File } from "expo-file-system";
import { useCallback, useEffect, useRef } from "react";
import { currentUserId } from "@/model/chat_store";
import { joinRoom, type RoomLink } from "@/model/room_socket";
import type { OfficeKind } from "../../../modules/office";

/** The room closes on anything larger, so a big file reaches the others once they open it again. */
const largest = 2_000_000;
/** How long to wait before joining again, by how often it failed. */
const again = [1_000, 3_000, 10_000, 30_000];

/**
 * Joins the live room of a document, sheet or slides: it says who else is in the file, and hands them
 * what is saved here. Their changes come as new versions of the file, like everywhere else on the phone.
 */
export function useOfficeRoom(
  where: { spaceId: string; fileId: string; kind: OfficeKind } | undefined,
  onPeople: (people: RoomPerson[]) => void,
): (uri: string) => void {
  const share = useRef<(uri: string) => void>(() => undefined);
  const spaceId = where?.spaceId;
  const fileId = where?.fileId;
  const kind = where?.kind;
  useEffect(() => {
    if (!spaceId || !fileId || !kind) return;
    let link: RoomLink | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let gone = false;
    let failures = 0;
    let revision = 0;
    let count = 0;
    let shown: RoomPerson[] = [];
    const client = crypto.getRandomValues(new Uint8Array(4)).reduce((sum, byte) => sum * 256 + byte, 0);
    let clock = 0;
    const tell = (people: RoomPerson[]) => {
      if (sameRoomPeople(shown, people)) return;
      shown = people;
      onPeople(people);
    };
    const join = (address?: string) => {
      const states = new Map<number, unknown>();
      const clocks = new Map<number, number>();
      let inside = false;
      let moved: string | undefined;
      const seen = (seq: unknown) => {
        if (typeof seq === "number") revision = Math.max(revision, seq);
      };
      const here = () => link?.sendFrame(awarenessOf(client, ++clock, { presence: { active: true, kind } }));
      link = joinRoom(
        spaceId,
        { file: fileId, mode: "oplog" },
        {
          opened: () => link?.sendFrame(askWhoIsIn()),
          text: (message) => {
            if (message.type === "moved" && typeof message.url === "string") moved = message.url;
            seen(message.seq);
            if (message.type !== "oplog_synced") return;
            inside = true;
            failures = 0;
            here();
          },
          frame: (bytes) => {
            if (asksWhoIsIn(bytes)) {
              if (inside) here();
            } else if (readAwareness(bytes, states, clocks)) tell(roomPeople(states, client, currentUserId()));
          },
          closed: (code) => {
            link = undefined;
            tell([]);
            if (gone || finalRoomCloses.has(code)) return;
            const soon = code === roomCloses.moved || code === roomCloses.reauth;
            const wait = soon && !failures ? 0 : again[Math.min(failures, again.length - 1)]!;
            failures += 1;
            timer = setTimeout(() => join(moved), wait);
          },
        },
        address,
      );
    };
    share.current = (uri) => {
      const file = new File(uri);
      if (!link || !file.exists || file.size * 1.34 > largest) return;
      void file.base64().then(
        (bytesBase64) =>
          link?.sendText({
            type: "oplog_append",
            ref: `op_${++count}`,
            payload: { baseRev: revision, participant: `human:${fileId}`, op: { kind, action: "edit", author: "human", bytesBase64 } },
          }),
        () => undefined,
      );
    };
    join();
    return () => {
      gone = true;
      clearTimeout(timer);
      share.current = () => undefined;
      link?.sendFrame(awarenessOf(client, ++clock, null));
      link?.leave();
      onPeople([]);
    };
  }, [fileId, kind, onPeople, spaceId]);
  return useCallback((uri: string) => share.current(uri), []);
}
